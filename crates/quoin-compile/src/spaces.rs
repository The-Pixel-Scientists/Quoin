// SPDX-License-Identifier: AGPL-3.0-or-later
//! Empty space between paragraphs (issue #427), which Typst's HTML leaves
//! out. One that takes what the page has left puts a name in the middle of a
//! certificate, or a date at the foot of a title page. Word has nothing like
//! it, so the pages are set once more to see how high each one comes out.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::LazyLock;

use typst::foundations::{
    CastInfo, Content, Dict, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Recipe,
    Resolve, Scope, Selector, Str, TargetElem, Transformation, Value,
};
use typst::introspection::{Introspector, MetadataElem};
use typst::layout::{BlockBody, BlockElem, Fr, LayoutElem, Length, Sizing, Spacing, VElem};
use typst::syntax::Span;
use typst::{Library, World};
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode, attr as names};
use typst_layout::PagedDocument;

use crate::dom::attr;

/// How high a space is, in points.
const HIGH: &str = "data-space";
/// Its share of what the page has left, where it is one of those.
const SHARE: &str = "data-share";
/// Less than this is a matter of looks, which each format has its own of.
const LEAST: f64 = 6.0;
/// How much of such a space Word gets. Its lines are often a little higher,
/// and one line too many starts a page.
const SURE: f64 = 0.9;
/// How high one is in a web page, which has no foot, for each share.
const ON_SCREEN: f64 = 48.0;
/// What a measured space is known by.
const KEY: &str = "quoin-space";

/// A space in the document.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Space {
    /// In points.
    pub(crate) high: f64,
    /// Its share of what the page has left.
    pub(crate) share: Option<f64>,
}

/// The space that `el` is there for.
pub(crate) fn of(el: &HtmlElement) -> Option<Space> {
    Some(Space {
        high: attr(el, HIGH)?.parse().ok()?,
        share: attr(el, SHARE).and_then(|s| s.parse().ok()),
    })
}

/// Has `library` keep the spaces in HTML.
pub(crate) fn keep(library: &mut Library) {
    rule(library, &KEEP);
}

/// Has `library` say how high those are that take what a page has left.
pub(crate) fn measure(library: &mut Library) {
    rule(library, &MEASURE);
}

fn rule(library: &mut Library, function: &'static NativeFuncData) {
    library.styles.push(Recipe::new(
        Some(Selector::Elem(VElem::ELEM, None)),
        Transformation::Func(Func::from(function)),
        Span::detached(),
    ));
}

const fn function(name: &'static str, call: NativeFuncPtr, contextual: bool) -> NativeFuncData {
    NativeFuncData {
        function: call,
        name,
        title: "Space",
        docs: "",
        def_site: None,
        keywords: &[],
        contextual,
        scope: LazyLock::new(&Scope::new),
        params: LazyLock::new(&Vec::new),
        returns: LazyLock::new(&|| CastInfo::Any),
    }
}

static KEEP: NativeFuncData = function(
    "v",
    NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let (Ok(styles), Some(space)) = (context.styles(), it.to_packed::<VElem>()) else {
            return Ok(it.into_value());
        };
        if !styles.get(TargetElem::target).is_html() || space.weak.get(styles) {
            return Ok(it.into_value());
        }
        let (high, share) = match space.amount {
            Spacing::Fr(share) => (0.0, Some(share.get())),
            Spacing::Rel(high) => (high.abs.resolve(styles).to_pt(), None),
        };
        if share.is_none() && high < LEAST {
            return Ok(it.into_value());
        }
        let mut held = HtmlElem::new(typst_html::tag::div)
            .with_attr(HtmlAttr::constant(HIGH), high.to_string());
        if let Some(share) = share {
            held = held.with_attr(HtmlAttr::constant(SHARE), share.to_string());
        }
        Ok(held.pack().spanned(it.span()).into_value())
    }),
    true,
);

static MEASURE: NativeFuncData = function(
    "v",
    NativeFuncPtr(&|_, _, args| {
        let it: Content = args.expect("element")?;
        let share = match it.to_packed::<VElem>().map(|v| v.amount) {
            Some(Spacing::Fr(share)) => share,
            _ => return Ok(it.into_value()),
        };
        // The layout says how high it is to a function that knows whose it is.
        let whose = Str::from(it.span().into_raw().to_string());
        let mut whose = typst::foundations::Args::new(it.span(), [whose]);
        let says = LayoutElem::new(Func::from(&SAYS).with(&mut whose));
        Ok(BlockElem::new()
            .with_height(Sizing::Fr(Fr::new(share.get())))
            .with_above(typst::foundations::Smart::Custom(Spacing::Rel(
                Default::default(),
            )))
            .with_below(typst::foundations::Smart::Custom(Spacing::Rel(
                Default::default(),
            )))
            .with_body(Some(BlockBody::Content(says.pack())))
            .pack()
            .into_value())
    }),
    false,
);

static SAYS: NativeFuncData = function(
    "says",
    NativeFuncPtr(&|_, _, args| {
        let whose: Str = args.expect("whose")?;
        let size: Dict = args.expect("size")?;
        let high = size
            .get("height")
            .ok()
            .and_then(|h| h.clone().cast::<Length>().ok());
        let mut held = Dict::new();
        held.insert(KEY.into(), whose.into_value());
        held.insert(
            "high".into(),
            Value::Float(high.map_or(0.0, |h| h.abs.to_pt())),
        );
        Ok(MetadataElem::new(held.into_value()).pack().into_value())
    }),
    false,
);

/// How high each space came out in `drawn` that takes what a page has left,
/// by where it is in the source. One in a loop comes out more than once.
fn heights(drawn: &PagedDocument) -> HashMap<String, Vec<f64>> {
    let mut out: HashMap<String, Vec<f64>> = HashMap::new();
    for found in drawn.introspector().query(&MetadataElem::ELEM.select()) {
        let Some(said) = found.to_packed::<MetadataElem>() else {
            continue;
        };
        if let Value::Dict(said) = &said.value
            && let Ok(Value::Str(whose)) = said.get(KEY)
            && let Ok(Value::Float(high)) = said.get("high")
        {
            out.entry(whose.to_string()).or_default().push(*high);
        }
    }
    out
}

/// Says how high those spaces are that take what the page has left. `world`
/// has the rule of [`measure`], and is asked only where there are any.
pub(crate) fn settle(document: &mut HtmlDocument, world: &dyn World) {
    if !any(document.root()) {
        return;
    }
    let drawn = typst::compile::<PagedDocument>(world).output.ok();
    let mut heights = drawn.as_ref().map(heights).unwrap_or_default();
    heights.values_mut().for_each(|all| all.reverse());
    put(document.root_mut(), &mut heights);
}

fn any(el: &HtmlElement) -> bool {
    attr(el, SHARE).is_some()
        || (el.children.iter()).any(|c| matches!(c, HtmlNode::Element(e) if any(e)))
}

fn put(el: &mut HtmlElement, heights: &mut HashMap<String, Vec<f64>>) {
    if attr(el, SHARE).is_some() {
        let all = heights.get_mut(&el.span.into_raw().to_string());
        let high = all.and_then(Vec::pop).unwrap_or_default() * SURE;
        el.attrs
            .0
            .retain(|(name, _)| *name != HtmlAttr::constant(HIGH));
        el.attrs
            .push(HtmlAttr::constant(HIGH), format!("{high:.1}"));
    }
    if any(el) {
        for node in el.children.make_mut() {
            if let HtmlNode::Element(child) = node {
                put(child, heights);
            }
        }
    }
}

/// Gives the spaces in `el` their height with CSS.
pub(crate) fn as_css(el: &mut HtmlElement) {
    if let Some(space) = of(el) {
        let high = space.share.map_or(space.high, |share| share * ON_SCREEN);
        let mut style = String::new();
        let _ = write!(style, "height: {high:.0}pt");
        el.attrs.0.retain(|(name, _)| {
            ![HtmlAttr::constant(HIGH), HtmlAttr::constant(SHARE)].contains(name)
        });
        el.attrs.push(names::style, style);
        return;
    }
    if !el
        .children
        .iter()
        .any(|c| matches!(c, HtmlNode::Element(_)))
    {
        return;
    }
    for node in el.children.make_mut() {
        if let HtmlNode::Element(child) = node {
            as_css(child);
        }
    }
}
