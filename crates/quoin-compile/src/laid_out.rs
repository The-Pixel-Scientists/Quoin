// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words that a document lays out on the page with `align`, `grid`,
//! `columns` and the like (issue #228). Typst's HTML writer, which Word
//! files, web pages, EPUB and LaTeX start from, leaves those calls out with
//! everything in them. Here they give way to what they hold, in reading
//! order.

use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Element, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr,
    Recipe, Scope, Selector, StyleChain, TargetElem, Transformation, Value, dict,
};
use typst::layout::{
    Abs, AlignElem, ColumnsElem, GridChild, GridElem, GridItem, HAlignment, LayoutElem, MoveElem,
    PadElem, PlaceElem, RotateElem, ScaleElem, SkewElem, StackChild, StackElem,
};
use typst::syntax::Span;
use typst::visualize::{CircleElem, EllipseElem, RectElem, SquareElem};
use typst_html::{HtmlElem, HtmlElement};

use crate::dom::attr;

const CENTRED: &str = "text-align: center";
const RIGHT: &str = "text-align: right";
const LEFT: &str = "text-align: left";

/// Adds a rule for each of them to `library`.
pub(crate) fn keep_words(library: &mut Library) {
    let elements: [Element; 15] = [
        LayoutElem::ELEM,
        AlignElem::ELEM,
        PadElem::ELEM,
        ColumnsElem::ELEM,
        GridElem::ELEM,
        StackElem::ELEM,
        PlaceElem::ELEM,
        MoveElem::ELEM,
        RotateElem::ELEM,
        ScaleElem::ELEM,
        SkewElem::ELEM,
        RectElem::ELEM,
        SquareElem::ELEM,
        CircleElem::ELEM,
        EllipseElem::ELEM,
    ];
    for element in elements {
        library.styles.push(Recipe::new(
            Some(Selector::Elem(element, None)),
            Transformation::Func(Func::from(&WORDS)),
            Span::detached(),
        ));
    }
}

/// `center`, `right` or `left` for a block that [`keep_words`] made of an `align`.
pub(crate) fn side(el: &HtmlElement) -> Option<&'static str> {
    match attr(el, "style")? {
        CENTRED => Some("center"),
        RIGHT => Some("right"),
        LEFT => Some("left"),
        _ => None,
    }
}

static WORDS: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|engine, context, args| {
        let it: Content = args.expect("element")?;
        // A drawing that goes in as a picture is laid out as on the page.
        let flows = context
            .styles()
            .is_ok_and(|s| s.get(TargetElem::target).is_html());
        if !flows {
            return Ok(it.into_value());
        }
        // One that asks how much room there is, where there are no pages,
        // hears of an A4 page with Typst's own margins.
        if let Some(layout) = it.to_packed::<LayoutElem>() {
            let room = dict! {
                "width" => Abs::mm(160.0),
                "height" => Abs::mm(247.0),
            };
            let made = layout.func.call(engine, context, [room])?.display();
            return Ok(block(made).pack().into_value());
        }
        Ok(held_by(&it).unwrap_or(it).into_value())
    }),
    name: "words",
    title: "Words",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

fn block(body: Content) -> HtmlElem {
    HtmlElem::new(typst_html::tag::div).with_body(Some(body))
}

/// What a layout call holds, each part a block of its own. Nothing for a
/// shape with no words in it.
fn held_by(it: &Content) -> Option<Content> {
    let row = |parts: Vec<Content>| {
        let blocks = parts.into_iter().map(|p| block(p).pack());
        Content::sequence(blocks)
    };
    if let Some(grid) = it.to_packed::<GridElem>() {
        let cell = |item: &GridItem| match item {
            GridItem::Cell(cell) => Some(cell.body.clone()),
            _ => None,
        };
        let mut cells = Vec::new();
        for child in &grid.children {
            match child {
                GridChild::Header(h) => cells.extend(h.children.iter().filter_map(cell)),
                GridChild::Footer(f) => cells.extend(f.children.iter().filter_map(cell)),
                GridChild::Item(item) => cells.extend(cell(item)),
            }
        }
        return Some(row(cells));
    }
    if let Some(stack) = it.to_packed::<StackElem>() {
        let parts = stack.children.iter().filter_map(|child| match child {
            StackChild::Block(body) => Some(body.clone()),
            StackChild::Spacing(_) => None,
        });
        return Some(row(parts.collect()));
    }
    let Ok(Value::Content(body)) = it.get_by_name("body") else {
        return None;
    };
    let style = it.to_packed::<AlignElem>().and_then(|align| {
        match align.alignment.get(StyleChain::default()).x()? {
            HAlignment::Center => Some(CENTRED),
            HAlignment::Right | HAlignment::End => Some(RIGHT),
            HAlignment::Left | HAlignment::Start => Some(LEFT),
        }
    });
    let made = block(body);
    Some(match style {
        Some(style) => made.with_attr(typst_html::attr::style, style).pack(),
        None => made.pack(),
    })
}
