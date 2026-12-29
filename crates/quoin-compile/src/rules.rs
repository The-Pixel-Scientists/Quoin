// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines across the page. Typst draws them on pages and leaves them out of
//! HTML, which the exports to Word, LaTeX, EPUB and the web start from. One
//! in a box among words is a blank to fill in, such as after "Name:". So is
//! an empty box with a line under it, which may go on to the side of the page
//! (issue #423), or a line all round it (issue #483). What follows `h(1fr)` is
//! at the right of its line (#424), perhaps with dots up to it (#485). Who a
//! quotation is from is on the right on the pages, and on the left there.

use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Packed,
    Recipe, Resolve, Scope, Selector, Smart, StyleChain, TargetElem, Transformation,
};
use typst::layout::{
    Abs, AlignElem, Alignment, Angle, BlockBody, BlockElem, BoxElem, HAlignment, HElem, Rel,
    RepeatElem, Sizing, Spacing,
};
use typst::model::QuoteElem;
use typst::syntax::Span;
use typst::visualize::LineElem;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode, attr as names};

use crate::dom::{attr, is_block, tag};

/// Holds how long a line is, in points, until [`settle`] has read it.
const LONG: &str = "data-long";
/// On a blank that goes on to the side of the page, how high it is in points.
const FILL: &str = "data-fill-in";
/// On an empty box as wide as the page's writing, how high it is in points.
const DRAW: &str = "data-draw-in";
/// On what pushes the words after it to the right.
const GAP: &str = "data-gap";
/// What it says where dots go up to them.
const DOTS: &str = "dots";
/// What stands for those where a format has nothing better.
const SOME_DOTS: &str = " ..... ";
/// On what has the words after it start at the next stop.
const TAB: &str = "data-tab";
/// How far apart the stops are, in centimetres. A tab in a document is a space
/// as wide as one of them, and the pages line up what comes after it.
pub(crate) const STOP: f64 = 1.27;
/// What stands for one where a format has nothing better.
const SPACE: &str = "\u{2003}\u{2003}";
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
        (HElem::ELEM, &TO_RIGHT),
        (QuoteElem::ELEM, &FROM),
        (BlockElem::ELEM, &TOGETHER),
    ] {
        library.styles.push(Recipe::new(
            Some(Selector::Elem(element, None)),
            Transformation::Func(Func::from(rule)),
            Span::detached(),
        ));
    }
}

/// How what is kept on one page is said in the HTML (issue #455). Printed web
/// pages and e-books do as it says.
const KEPT: &str = "break-inside: avoid";

/// Whether `el` is what a document keeps on one page.
pub(crate) fn is_kept(el: &HtmlElement) -> bool {
    attr(el, "style") == Some(KEPT)
}

static TOGETHER: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        let html = styles.get(TargetElem::target).is_html();
        let plain = StyleChain::default();
        // A panel that a template draws has a colour or a line, too.
        let kept = |b: &&Packed<BlockElem>| {
            // One with a height of its own holds a part in columns (#501).
            let high = !matches!(b.height.get(plain), Sizing::Auto);
            html && !high && !b.breakable.get(plain) && b.fill.get_ref(plain).is_none() && {
                let lines = b.stroke.get_cloned(plain);
                let lines = [lines.left, lines.top, lines.right, lines.bottom];
                lines.into_iter().all(|side| side.flatten().is_none())
            }
        };
        // Typst puts a figure in one of its own.
        let figure = |b: &&Packed<BlockElem>| match b.body.get_ref(plain) {
            Some(BlockBody::Content(body)) => body.is::<HtmlElem>(),
            _ => false,
        };
        let block = it.to_packed::<BlockElem>();
        if block.filter(kept).is_none_or(|b| figure(&b)) {
            return Ok(it.into_value());
        }
        Ok(HtmlElem::new(typst_html::tag::div)
            .with_attr(names::style, KEPT)
            .with_body(Some(it))
            .pack()
            .into_value())
    }),
    name: "block",
    title: "Block",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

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
        let dots = |b: &Packed<BoxElem>| {
            let repeated =
                (b.body.get_ref(styles).as_ref()).and_then(|b| b.to_packed::<RepeatElem>());
            matches!(b.width.get(styles), Sizing::Fr(_))
                && repeated.is_some_and(|r| r.body.plain_text().trim() == ".")
        };
        if html && it.to_packed::<BoxElem>().is_some_and(dots) {
            return Ok(HtmlElem::new(typst_html::tag::span)
                .with_attr(HtmlAttr::constant(GAP), DOTS)
                .pack()
                .into_value());
        }
        let empty = |b: &&Packed<BoxElem>| {
            let sides = b.stroke.get_cloned(styles);
            let other = [sides.left, sides.top, sides.right];
            let line = |side: Option<Option<_>>| side.flatten().is_some();
            let mut other = other.into_iter().map(line);
            // All of them, or none.
            let first = other.next();
            b.body.get_ref(styles).is_none()
                && line(sides.bottom)
                && other.all(|side| Some(side) == first)
        };
        let Some(blank) = it.to_packed::<BoxElem>().filter(|_| html).filter(empty) else {
            return Ok(it.into_value());
        };
        let round = blank.stroke.get_cloned(styles).top.flatten().is_some();
        let points = |n: f64| format!("{n:.2}");
        let (name, value) = match blank.width.get(styles) {
            Sizing::Fr(_) => {
                let high = match blank.height.get(styles) {
                    Smart::Custom(high) => high.abs.resolve(styles).to_pt(),
                    Smart::Auto => 0.0,
                };
                (if round { DRAW } else { FILL }, points(high))
            }
            _ if round => return Ok(it.into_value()),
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

static TO_RIGHT: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let html = (context.styles()).is_ok_and(|s| s.get(TargetElem::target).is_html());
        let is = match it.to_packed::<HElem>().filter(|_| html).map(|h| h.amount) {
            Some(Spacing::Fr(_)) => GAP,
            Some(Spacing::Rel(wide)) if wide == Rel::from(Abs::cm(STOP)) => TAB,
            _ => return Ok(it.into_value()),
        };
        Ok(HtmlElem::new(typst_html::tag::span)
            .with_attr(HtmlAttr::constant(is), "")
            .pack()
            .into_value())
    }),
    name: "h",
    title: "Spacing (H)",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

/// Whether `el` pushes the words after it to the right.
pub(crate) fn is_gap(el: &HtmlElement) -> bool {
    attr(el, GAP).is_some()
}

/// Whether dots go up to the words that `el` pushes to the right.
pub(crate) fn is_dots(el: &HtmlElement) -> bool {
    attr(el, GAP) == Some(DOTS)
}

/// Whether the words after `el` start at the next stop.
pub(crate) fn is_tab(el: &HtmlElement) -> bool {
    attr(el, TAB).is_some()
}

/// How high a blank is that goes on to the side of the page, in points, where
/// `el` is one.
pub(crate) fn fills(el: &HtmlElement) -> Option<f64> {
    attr(el, FILL)?.parse().ok()
}

/// How high an empty box is that goes on to the side of the page, in points,
/// where `el` is one.
pub(crate) fn to_draw_in(el: &HtmlElement) -> Option<f64> {
    attr(el, DRAW)?.parse().ok()
}

/// Has the words after a gap at the right of their line with CSS. In a line
/// with more gaps than one, the parts are spread along it.
fn part_lines(el: &mut HtmlElement) {
    let gap = |c: &HtmlNode| matches!(c, HtmlNode::Element(e) if is_gap(e));
    if !el.children.iter().any(gap) {
        return;
    }
    let side = match attr(el, "dir") {
        Some("rtl") => "float: left",
        _ => "float: right",
    };
    let is_break = |c: &HtmlNode| matches!(c, HtmlNode::Element(e) if tag(e) == "br");
    let ends = |c: &HtmlNode| is_break(c) || matches!(c, HtmlNode::Element(e) if is_block(e));
    let mut out: Vec<HtmlNode> = Vec::new();
    // Whether what came last is a block, and needs no break after it.
    let mut block = false;
    for line in el.children.split_inclusive(ends) {
        let (line, end) = match line.split_last() {
            Some((last, line)) if ends(last) => (line, Some(last)),
            _ => (line, None),
        };
        let parts: Vec<_> = line.split(gap).collect();
        let dots = |c: &HtmlNode| matches!(c, HtmlNode::Element(e) if is_dots(e));
        match parts.as_slice() {
            // What is between the parts is one of them, and takes the room.
            _ if line.iter().any(dots) => {
                block = true;
                let mut held = Vec::new();
                let between = line.iter().filter(|c| gap(c)).map(dots);
                for (n, dots) in std::iter::once(false).chain(between).enumerate() {
                    if n > 0 {
                        held.push(span(Vec::new(), if dots { DOTTED } else { "flex: 1" }));
                    }
                    held.push(span(parts[n].to_vec(), ""));
                }
                out.push(span(
                    held,
                    "display: flex; align-items: baseline; gap: 0.3em",
                ));
            }
            [words, last] if !is_empty(words) => {
                out.extend(words.iter().cloned());
                out.push(span(last.to_vec(), side));
            }
            [_] | [] => out.extend(line.iter().cloned()),
            parts => {
                block = true;
                let style = match parts.len() {
                    2 => "display: block; text-align: end",
                    _ => "display: flex; justify-content: space-between; gap: 1em",
                };
                let held = match parts {
                    [_, last] => last.to_vec(),
                    _ => parts.iter().map(|p| span(p.to_vec(), "")).collect(),
                };
                out.push(span(held, style));
            }
        }
        out.extend(end.filter(|end| !block || !is_break(end)).cloned());
        block = false;
    }
    el.children = out.into_iter().collect();
}

/// Whether nothing in `nodes` shows.
pub(crate) fn is_empty(nodes: &[HtmlNode]) -> bool {
    nodes.iter().all(|node| match node {
        HtmlNode::Tag(_) => true,
        HtmlNode::Text(text, _) => text.trim().is_empty(),
        HtmlNode::Element(e) => {
            let blank = fills(e).or(to_draw_in(e)).is_some();
            tag(e) == "span" && !blank && is_empty(&e.children)
        }
        HtmlNode::Frame(_) => false,
    })
}

/// Dots as wide as the room there is, with CSS.
const DOTTED: &str = "flex: 1; min-width: 2em; border-bottom: 0.1em dotted";

fn span(held: Vec<HtmlNode>, style: &str) -> HtmlNode {
    let mut out = HtmlElement::new(typst_html::tag::span).with_children(held.into_iter().collect());
    if !style.is_empty() {
        out.attrs.push(names::style, style);
    }
    out.into()
}

fn add_style(el: &mut HtmlElement, more: &str) {
    let style = match attr(el, "style") {
        Some(style) => format!("{}; {more}", style.trim_end_matches([';', ' '])),
        None => more.to_owned(),
    };
    el.attrs.0.retain(|(name, _)| *name != names::style);
    el.attrs.push(names::style, style);
}

/// Draws the blanks that go on to the side of the page with CSS: each is as
/// wide as the whole line and takes up no room in it, and what holds it cuts
/// off the end. Where the lines start from the right, so does the cut.
pub(crate) fn as_css(el: &mut HtmlElement) {
    part_lines(el);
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
        if is_tab(e) {
            e.attrs
                .0
                .retain(|(name, _)| *name != HtmlAttr::constant(TAB));
            let style = format!("white-space: pre-wrap; tab-size: {STOP}cm");
            e.attrs.push(names::style, style);
            continue;
        }
        if let Some(high) = to_draw_in(e) {
            e.attrs
                .0
                .retain(|(name, _)| *name != HtmlAttr::constant(DRAW));
            let style = format!(
                "display: inline-block; box-sizing: border-box; width: 100%; height: {high}pt; border: 0.5pt solid"
            );
            e.attrs.push(names::style, style);
            continue;
        }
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
        add_style(el, cut);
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
        if is_gap(e) {
            let words = if is_dots(e) { SOME_DOTS } else { SPACE };
            e.children.push(HtmlNode::text(words, e.span));
            continue;
        }
        if is_tab(e) {
            e.children.push(HtmlNode::text("\t", e.span));
            continue;
        }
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
