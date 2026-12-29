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
    Recipe, Scope, Selector, SequenceElem, StyleChain, StyledElem, TargetElem, Transformation,
    Value, dict,
};
use typst::layout::{
    Abs, AlignElem, ColbreakElem, ColumnsElem, Dir, GridChild, GridElem, GridItem, HAlignment,
    LayoutElem, MoveElem, PadElem, PlaceElem, RotateElem, ScaleElem, Sizing, SkewElem, StackChild,
    StackElem,
};
use typst::model::{FigureElem, ParbreakElem, TableCell, TableElem};
use typst::syntax::Span;
use typst::text::{Lang, SpaceElem, TextElem};
use typst::visualize::{CircleElem, EllipseElem, ImageElem, RectElem, SquareElem};
use typst_html::{HtmlDocument, HtmlElem, HtmlElement, HtmlNode};

use crate::dom::{attr, tag};
use crate::table_look;

const CENTRED: &str = "text-align: center";
const RIGHT: &str = "text-align: right";
const LEFT: &str = "text-align: left";

/// Adds a rule for each of them to `library`.
pub(crate) fn keep_words(library: &mut Library) {
    let elements: [Element; 17] = [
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
        TableCell::ELEM,
        TableElem::ELEM,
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

/// How many pictures stand next to each other in a block that [`keep_words`]
/// made of a grid of them (issue #370). Each is in a block of its own.
pub(crate) fn beside(el: &HtmlElement) -> Option<usize> {
    attr(el, "class")?.strip_prefix(BESIDE)?.parse().ok()
}

/// How much of the row each of its columns has, where they are not all as
/// wide as each other (issue #514). They add up to one.
pub(crate) fn shares(el: &HtmlElement, columns: usize) -> Vec<f64> {
    let tracks = attr(el, "style").and_then(|s| s.split_once(TRACKS));
    let tracks = tracks.map_or("", |(_, tracks)| tracks);
    let each = tracks.split(FROM_NONE).skip(1);
    let each = each.filter_map(|t| t.trim_end().strip_suffix("fr)")?.parse().ok());
    let each: Vec<f64> = each.collect();
    let all: f64 = each.iter().sum();
    match each.len() == columns && all > 0.0 {
        true => each.iter().map(|w| w / all).collect(),
        false => vec![1.0 / columns as f64; columns],
    }
}

const TRACKS: &str = "grid-template-columns: ";
const FROM_NONE: &str = "minmax(0, ";

/// The pictures of such a block.
pub(crate) fn pictures(el: &HtmlElement) -> impl Iterator<Item = &HtmlElement> {
    el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => Some(e),
        _ => None,
    })
}

const BESIDE: &str = "beside-";

/// How a part of the page in two or three columns is said (issue #501), which
/// web pages and e-books do as it says.
const COLUMNS: [(usize, &str); 2] = [
    (2, "columns: 2; column-gap: 2em"),
    (3, "columns: 3; column-gap: 2em"),
];

/// How many columns what is in the block `el` is in, where [`keep_words`]
/// made it of some.
pub(crate) fn columns(el: &HtmlElement) -> Option<usize> {
    let style = attr(el, "style")?;
    let found = COLUMNS.iter().find(|(_, said)| *said == style)?;
    Some(found.0)
}

/// Has a break between two columns be one on a web page, where nothing else
/// says so.
pub(crate) fn keep_breaks(library: &mut Library) {
    let mark = HtmlElem::new(typst_html::tag::div);
    let mark = mark.with_attr(typst_html::attr::style, "break-before: column");
    library.styles.push(Recipe::new(
        Some(Selector::Elem(ColbreakElem::ELEM, None)),
        Transformation::Content(mark.pack()),
        Span::detached(),
    ));
}

/// Whether all there is in `body` is one picture or figure.
fn is_picture(body: &Content) -> bool {
    fn count(body: &Content, pictures: &mut usize) -> bool {
        if let Some(all) = body.to_packed::<SequenceElem>() {
            all.children.iter().all(|c| count(c, pictures))
        } else if let Some(styled) = body.to_packed::<StyledElem>() {
            count(&styled.child, pictures)
        } else if let Some(align) = body.to_packed::<AlignElem>() {
            count(&align.body, pictures)
        } else if body.is::<FigureElem>() || body.is::<ImageElem>() {
            *pictures += 1;
            true
        } else {
            body.is::<SpaceElem>() || body.is::<ParbreakElem>()
        }
    }
    let mut pictures = 0;
    count(body, &mut pictures) && pictures == 1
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
        if let Some(table) = it.to_packed::<TableElem>() {
            return Ok(table_look::told(table).unwrap_or(it).into_value());
        }
        let rtl = context
            .styles()
            .is_ok_and(|s| s.resolve(TextElem::dir) == Dir::RTL);
        Ok(held_by(&it, rtl).unwrap_or(it).into_value())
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

/// The style for `side`, where the words start at the right if `rtl`.
fn style(side: HAlignment, rtl: bool) -> &'static str {
    match side {
        HAlignment::Center => CENTRED,
        HAlignment::Start if rtl => RIGHT,
        HAlignment::End if rtl => LEFT,
        HAlignment::Right | HAlignment::End => RIGHT,
        HAlignment::Left | HAlignment::Start => LEFT,
    }
}

/// Gives a table's cells the side that the one block in them is on, and
/// takes the block away: it would make a paragraph of a word or a number.
/// Says which side the lines start from, where the language is one of those
/// that start at the right (issue #379).
pub(crate) fn settle(document: &mut HtmlDocument) {
    let root = document.root_mut();
    cells(root);
    let language = attr(root, "lang").and_then(|l| l.split('-').next()?.parse::<Lang>().ok());
    if language.is_some_and(|l| l.dir() == Dir::RTL) {
        root.attrs.push(typst_html::attr::dir, "rtl");
    }
}

fn cells(el: &mut HtmlElement) {
    if matches!(&*tag(el), "td" | "th")
        && let Some(style) = lifted(el)
    {
        el.attrs.push(typst_html::attr::style, style);
    }
    for node in el.children.make_mut() {
        if let HtmlNode::Element(child) = node {
            cells(child);
        }
    }
}

/// Takes away the block that says a side, when it is all there is in `el`,
/// and answers its style. A rule for the words of a heading row may have put
/// them in something else first, such as `strong`.
fn lifted(el: &mut HtmlElement) -> Option<String> {
    // Signs of where things are may stand beside it, and stay.
    let nodes = el.children.make_mut();
    let mut held = (0..nodes.len()).filter(|n| !matches!(nodes[*n], HtmlNode::Tag(_)));
    let (Some(at), None) = (held.next(), held.next()) else {
        return None;
    };
    let HtmlNode::Element(only) = &mut nodes[at] else {
        return None;
    };
    match &*tag(only) {
        "div" => {
            side(only)?;
            let style = attr(only, "style")?.to_owned();
            let inside = only.children.clone();
            let (before, after) = (&nodes[..at], &nodes[at + 1..]);
            let all = before.iter().cloned().chain(inside);
            el.children = all.chain(after.iter().cloned()).collect();
            Some(style)
        }
        "strong" | "b" | "em" | "i" | "span" | "mark" | "u" | "small" => lifted(only),
        _ => None,
    }
}

fn block(body: Content) -> HtmlElem {
    HtmlElem::new(typst_html::tag::div).with_body(Some(body))
}

/// What a layout call holds, each part a block of its own. Nothing for a
/// shape with no words in it.
fn held_by(it: &Content, rtl: bool) -> Option<Content> {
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
        let tracks = &grid.columns.get_ref(StyleChain::default()).0;
        // A last row that is not full leaves room at its end (issue #514),
        // unless its columns are as wide as what is in them.
        let across = match tracks.iter().all(|t| t.is_fractional()) {
            true => tracks.len(),
            false => tracks.len().min(cells.len()),
        };
        if across > 1 && cells.iter().all(is_picture) {
            // As many as fit where there is little room, such as on a phone.
            let gaps = across - 1;
            let parts = tracks.iter().filter_map(|t| match t {
                Sizing::Fr(fr) => Some(fr.get()),
                _ => None,
            });
            let parts: Vec<f64> = parts.collect();
            let tracks = match parts.windows(2).any(|w| w[0] != w[1]) {
                true => {
                    let each = parts.iter().map(|fr| format!("{FROM_NONE}{fr}fr)"));
                    each.collect::<Vec<_>>().join(" ")
                }
                false => format!(
                    "repeat(auto-fill, minmax(max(8em, (100% - {gaps}em) / {across}), 1fr))"
                ),
            };
            let look = format!("display: grid; gap: 1em; {TRACKS}{tracks}");
            let made = block(row(cells))
                .with_attr(typst_html::attr::class, format!("{BESIDE}{across}"))
                .with_attr(typst_html::attr::style, look);
            return Some(made.pack());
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
    // A cell knows its side by now, whether it is the cell's own, its
    // column's or the table's. [`settle`] moves it from the block to the cell.
    if let Some(cell) = it.to_packed::<TableCell>() {
        let align = cell.align.get(StyleChain::default());
        let style = align.custom().and_then(|a| Some(style(a.x()?, rtl)))?;
        let held = block(cell.body.clone()).with_attr(typst_html::attr::style, style);
        return Some(held.pack());
    }
    let Ok(Value::Content(body)) = it.get_by_name("body") else {
        return None;
    };
    if let Some(columns) = it.to_packed::<ColumnsElem>() {
        let count = columns.count.get(StyleChain::default()).get();
        if let Some((_, style)) = COLUMNS.iter().find(|(n, _)| *n == count) {
            let made = block(body).with_attr(typst_html::attr::style, *style);
            return Some(made.pack());
        }
    }
    let style = it
        .to_packed::<AlignElem>()
        .and_then(|align| align.alignment.get(StyleChain::default()).x())
        .map(|side| style(side, rtl));
    let made = block(body);
    Some(match style {
        Some(style) => made.with_attr(typst_html::attr::style, style).pack(),
        None => made.pack(),
    })
}
