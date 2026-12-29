// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a template puts before the writing: a title, authors, an abstract
//! (issue #356). A template takes its slots apart itself, and Typst's HTML
//! does not say which words came from which, but each word knows where in the
//! source it was written.

use std::collections::HashMap;
use std::ops::Range;

use quoin_source::{Config, Document, OwnStyle, Slot, StyleLook};
use typst::ecow::EcoVec;
use typst::syntax::Span;
use typst::{World, WorldExt};
use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode};
use typst_layout::PagedDocument;

use crate::across;
use crate::dom::{attr, tag};
use crate::dress::{self, Part};
use crate::laid_out;
use crate::look::{self, Look};
use crate::own_styles;
use crate::panels::{self, Panel};
use crate::rows;

const SLOT: &str = "data-slot";
const LAST: &str = "data-ends";
const FRONT: &str = "data-front";
const PANEL: &str = "data-panel";
const CELL: &str = "data-cell";

/// What an export does with what stands before the writing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum As {
    /// Marks the slots, for LaTeX.
    Marks,
    /// Marks them, and puts what is on a tinted panel in one box, for Word.
    Boxes,
    /// Only the panels, as a web page has them.
    Panels,
}

/// The slot that `el` came from, where it stands before the writing.
pub(crate) fn slot(el: &HtmlElement) -> Option<&str> {
    attr(el, SLOT)
}

/// The parts of a panel `el` that stand next to each other, each with how
/// much of its width it has, of 1.
pub(crate) fn cells(el: &HtmlElement) -> Vec<(f64, &HtmlElement)> {
    let elements = el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => Some((attr(e, CELL)?.parse().ok()?, e)),
        _ => None,
    });
    elements.collect()
}

/// Whether nothing more of its slot follows `el`.
pub(crate) fn is_last(el: &HtmlElement) -> bool {
    attr(el, LAST).is_some()
}

/// Whether what stands before the writing starts with `el`, or has ended
/// before it.
pub(crate) fn turn(el: &HtmlElement) -> Option<bool> {
    attr(el, FRONT).map(|f| f == "starts")
}

/// The six digits of the colour of the panel that `el` is.
pub(crate) fn panel(el: &HtmlElement) -> Option<&str> {
    attr(el, PANEL)
}

/// How a template draws what stands before the writing.
#[derive(Debug, Default)]
pub(crate) struct Looks {
    /// By the name of the slot.
    panels: HashMap<String, Panel>,
    /// How much of the width of its panel a slot has, of 1, where others
    /// stand next to it.
    shares: HashMap<String, f64>,
    /// One for each slot whose words do not look like the writing.
    pub(crate) styles: Vec<OwnStyle>,
    /// How high the writing is.
    points: f64,
}

/// What the name of a slot's style starts with, so that it is not one of the
/// document's own.
const TEMPLATE: &str = "template-";

impl Looks {
    /// As `world`'s document was last `drawn`, where most of it looks like
    /// `look`.
    pub(crate) fn of(world: &dyn World, drawn: &PagedDocument, look: &Look) -> Self {
        let mut out = Self {
            points: look.points(),
            ..Self::default()
        };
        let (Some(slots), Some(words)) = (slots(world), look.letters(Part::Words)) else {
            return out;
        };
        let by = look.sheet().map_or(1.0, |s| s.by);
        let mut known = panels::drawn(world, drawn, &slots);
        for group in slots.chunk_by(|a, b| {
            let panel = |s: &Slot| known.get(&s.name)?.panel.as_ref();
            panel(a).zip(panel(b)).is_some_and(|(a, b)| a.is(b))
        }) {
            let drawn: Vec<_> = group.iter().filter_map(|s| known.get(&s.name)).collect();
            let shares = panels::shares(&drawn).into_iter().flatten();
            let names = group.iter().map(|s| s.name.clone());
            out.shares.extend(names.zip(shares));
        }
        for slot in &slots {
            let Some(drawn) = known.remove(&slot.name) else {
                continue;
            };
            let letters = drawn.letters().cloned();
            out.styles.extend(letters.and_then(|letters| {
                let size = letters.size * by;
                let new = StyleLook {
                    font: look::name(Some(letters.font.clone()))
                        .filter(|_| letters.font != words.font),
                    size: ((size - words.size).abs() > 0.25).then_some(size),
                    bold: letters.bold && !words.bold,
                    italic: letters.italic && !words.italic,
                    colour: (letters.colour.filter(|c| Some(*c) != words.colour))
                        .map(|c| format!("#{}", c.digits().to_lowercase())),
                    ..StyleLook::default()
                };
                (new != StyleLook::default()).then(|| OwnStyle {
                    name: format!("{TEMPLATE}{}", slot.name),
                    paragraph: true,
                    look: Some(new),
                    next: None,
                })
            }));
            out.panels
                .extend(drawn.panel.map(|p| (slot.name.clone(), p)));
        }
        out
    }

    fn style(&self, slot: &str) -> Option<&OwnStyle> {
        let is = |s: &&OwnStyle| s.name.strip_prefix(TEMPLATE) == Some(slot);
        self.styles.iter().find(is)
    }
}

/// Marks what stands before the writing in a document made with a template,
/// and gives it the template's `looks`.
pub(crate) fn settle(document: &mut HtmlDocument, world: &dyn World, looks: &Looks, how: As) {
    let Some(slots) = slots(world) else {
        return;
    };
    let Some(body) = body(document.root_mut()) else {
        return;
    };
    let side = out_of_side(body);
    settle_in(body, world, &slots, looks, how);
    if let Some(side) = side {
        back_in_side(body, side, how);
    }
}

/// Where a template sets all of it in the middle or to one side, such as a
/// certificate (issue #479), takes the pieces out of the block that does.
fn out_of_side(body: &mut HtmlElement) -> Option<HtmlElement> {
    let is_element = |c: &HtmlNode| matches!(c, HtmlNode::Element(_));
    let at = body.children.iter().position(is_element)?;
    if body.children.iter().skip(at + 1).any(is_element) {
        return None;
    }
    let HtmlNode::Element(side) = &mut body.children.make_mut()[at] else {
        return None;
    };
    laid_out::side(side)?;
    let mut side = side.clone();
    body.children = std::mem::take(&mut side.children);
    Some(side)
}

/// Puts them back. LaTeX sets a title in the middle itself.
fn back_in_side(body: &mut HtmlElement, mut side: HtmlElement, how: As) {
    let mut pieces = std::mem::take(&mut body.children).into_iter().peekable();
    let is_title = |c: &HtmlNode| matches!(c, HtmlNode::Element(e) if tag(e) == "h1");
    if how == As::Marks {
        while let Some(piece) =
            pieces.next_if(|c| is_title(c) || !matches!(c, HtmlNode::Element(_)))
        {
            body.children.push(piece);
        }
    }
    side.children = pieces.collect();
    body.children.push(HtmlNode::Element(side));
}

fn settle_in(body: &mut HtmlElement, world: &dyn World, slots: &[Slot], looks: &Looks, how: As) {
    let mut pieces: Vec<(usize, Option<&Slot>)> = Vec::new();
    let mut held = Vec::new();
    for (n, child) in body.children.iter().enumerate() {
        let HtmlNode::Element(e) = child else {
            continue;
        };
        // Words that the template itself has in the middle, or next to
        // others, are from more than one.
        if how == As::Boxes && holds_slots(e, world, slots) {
            pieces.push((n, None));
            held.push(n);
            continue;
        }
        let from = first_place(e, world).and_then(|at| {
            let holds = |s: &&Slot| s.marker.is_some() && s.content.contains(&at);
            slots.iter().find(holds)
        });
        pieces.push((n, from));
    }
    for n in held {
        if let HtmlNode::Element(e) = &mut body.children.make_mut()[n] {
            style_within(e, world, slots, looks);
        }
    }
    // A heading of the template's own goes with what is under it.
    for n in (1..pieces.len()).rev() {
        let (heading, from) = pieces[n - 1];
        if from.is_none()
            && let HtmlNode::Element(e) = &body.children[heading]
            && is_heading(e)
        {
            pieces[n - 1].1 = pieces[n].1.filter(|s| !s.main);
        }
    }
    let is_writing = |(_, slot): &(usize, Option<&Slot>)| slot.is_some_and(|s| s.main);
    let Some(ended) = pieces.iter().position(is_writing).filter(|n| *n > 0) else {
        return;
    };
    let (before, writing) = (&pieces[..ended], pieces[ended].0);
    let slotted = pieces.iter().filter(|piece| !is_writing(piece));
    let names: Vec<_> = slotted
        .filter_map(|(n, slot)| Some((*n, slot.as_ref()?.name.clone())))
        .collect();
    let children = body.children.make_mut();
    for (n, name) in &names {
        if let HtmlNode::Element(e) = &mut children[*n] {
            in_style(e, name, looks, how);
        }
    }
    if how != As::Panels {
        mark(body, before, writing);
    }
    if !looks.panels.is_empty() {
        stand(body, &names, looks, how);
    }
}

/// Gives `e`, which the slot `name` holds, the template's style for that.
fn in_style(e: &mut HtmlElement, name: &str, looks: &Looks, how: As) {
    if matches!(tag(e).as_str(), "p" | "div")
        && let Some(style) = looks.style(name)
    {
        match how {
            As::Panels => own_styles::dress(e, style, looks.points),
            _ => *e = own_styles::named(e, style),
        }
    }
}

/// The slot that the first words in `e` come from.
fn slot_of<'a>(e: &HtmlElement, world: &dyn World, slots: &'a [Slot]) -> Option<&'a Slot> {
    let at = first_place(e, world)?;
    let holds = |s: &&Slot| s.marker.is_some() && s.content.contains(&at);
    slots.iter().find(holds)
}

/// Whether `e` is a row of the template's parts, or a block that it has at
/// one side with whole parts of it inside.
fn holds_slots(e: &HtmlElement, world: &dyn World, slots: &[Slot]) -> bool {
    let is_main = |e: &HtmlElement| slot_of(e, world, slots).is_some_and(|s| s.main);
    rows::is(e)
        || laid_out::side(e).is_some()
            && !is_main(e)
            // One in the document's own words is in the source as they are.
            && e.span.id() != Some(world.main())
}

/// Gives the parts of slots in `e` the template's styles.
fn style_within(e: &mut HtmlElement, world: &dyn World, slots: &[Slot], looks: &Looks) {
    for child in e.children.make_mut() {
        let HtmlNode::Element(child) = child else {
            continue;
        };
        let holds = |c: &HtmlNode| match c {
            HtmlNode::Element(e) => tag(e) == "p" || tag(e) == "div" || is_heading(e),
            _ => false,
        };
        if tag(child) == "div" && child.children.iter().any(holds) {
            style_within(child, world, slots, looks);
        } else if let Some(slot) = slot_of(child, world, slots).filter(|s| !s.main) {
            in_style(child, &slot.name, looks, As::Boxes);
        }
    }
}

/// Says of the pieces `before` the writing which slot each came from.
fn mark(body: &mut HtmlElement, before: &[(usize, Option<&Slot>)], writing: usize) {
    let children = body.children.make_mut();
    let mut mark = |n: usize, name: &'static str, value: &str| {
        if let HtmlNode::Element(e) = &mut children[n] {
            e.attrs.push(HtmlAttr::constant(name), value);
        }
    };
    mark(before[0].0, FRONT, "starts");
    mark(writing, FRONT, "ended");
    for (i, (n, from)) in before.iter().enumerate() {
        let Some(slot) = from else {
            continue;
        };
        mark(*n, SLOT, &slot.name);
        let next = before.get(i + 1).and_then(|(_, s)| *s);
        if next.is_none_or(|s| s.name != slot.name) {
            mark(*n, LAST, "true");
        }
    }
}

/// Puts the pieces of the slots that stand on a panel in a box of its colour.
fn stand(body: &mut HtmlElement, names: &[(usize, String)], looks: &Looks, how: As) {
    let slot = |n: usize| names.iter().find(|(at, _)| *at == n).map(|(_, name)| name);
    let under = |n: usize| looks.panels.get(slot(n)?);
    let mut children: EcoVec<HtmlNode> = EcoVec::new();
    let mut open: Option<(&Panel, HtmlElement)> = None;
    for (n, child) in body.children.iter().enumerate() {
        let mut child = child.clone();
        // Only elements are in `names`. The space after one goes with it.
        let on = match &child {
            HtmlNode::Element(_) => under(n),
            _ => open.as_ref().map(|(panel, _)| *panel),
        };
        if !(open.as_ref().zip(on)).is_some_and(|((panel, _), on)| panel.is(on)) {
            children.extend(open.take().map(|(_, el)| HtmlNode::Element(el)));
            open = on.map(|panel| (panel, boxed(panel, how)));
        }
        let Some((panel, el)) = &mut open else {
            children.push(child);
            continue;
        };
        if let HtmlNode::Element(piece) = &mut child {
            // Where what is before the writing starts is said by the box.
            if let Some(turn) = attr(piece, FRONT).map(str::to_owned) {
                piece
                    .attrs
                    .0
                    .retain(|(name, _)| name.resolve().as_str() != FRONT);
                el.attrs.push(HtmlAttr::constant(FRONT), turn);
            }
            if let Some(colour) = &panel.words {
                in_colour(piece, colour);
            }
        }
        // Word has a cell for each of those that are next to each other.
        let share = slot(n).filter(|_| how == As::Boxes);
        let share = share.and_then(|name| Some((name, looks.shares.get(name)?)));
        if let Some((name, share)) = share {
            let last = el.children.make_mut().iter_mut().rev();
            let mut last = last.filter_map(|c| match c {
                HtmlNode::Element(e) => Some(e),
                _ => None,
            });
            if let Some(cell) = last.next()
                && attr(cell, CELL).is_some()
                && attr(cell, SLOT) == Some(name)
            {
                cell.children.push(child);
                continue;
            }
            let mut cell = HtmlElement::new(typst_html::tag::div);
            cell.attrs.push(HtmlAttr::constant(SLOT), name.as_str());
            let share = share.to_string();
            cell.attrs.push(HtmlAttr::constant(CELL), share);
            cell.children.push(child);
            child = HtmlNode::Element(cell);
        }
        el.children.push(child);
    }
    children.extend(open.map(|(_, el)| HtmlNode::Element(el)));
    body.children = children;
}

fn boxed(panel: &Panel, how: As) -> HtmlElement {
    let mut el = HtmlElement::new(typst_html::tag::div);
    if how == As::Panels {
        el.attrs.push(HtmlAttr::constant("class"), "template-panel");
        let colour = format!("background: #{}", panel.colour.to_lowercase());
        el.attrs.push(HtmlAttr::constant("style"), colour);
    } else {
        let colour = panel.colour.as_str();
        el.attrs.push(HtmlAttr::constant(PANEL), colour);
        if panel.wide {
            across::mark(&mut el);
        }
    }
    el
}

/// Puts the words in `el` in a colour, as [`crate::colours`] does.
fn in_colour(el: &mut HtmlElement, digits: &str) {
    if matches!(tag(el).as_str(), "math" | "svg") {
        return;
    }
    for child in el.children.make_mut() {
        match child {
            HtmlNode::Element(inside) => in_colour(inside, digits),
            HtmlNode::Text(..) => {
                let mut words = HtmlElement::new(typst_html::tag::span);
                let colour = format!("color: #{}", digits.to_lowercase());
                words.attrs.push(HtmlAttr::constant("style"), colour);
                words.children.push(child.clone());
                *child = HtmlNode::Element(words);
            }
            _ => {}
        }
    }
}

/// Where the writing is in the main file of a document made with a template.
pub(crate) fn writing(world: &dyn World) -> Option<Range<usize>> {
    let slots = slots(world)?;
    slots.into_iter().find(|s| s.main).map(|s| s.content)
}

fn is_heading(el: &HtmlElement) -> bool {
    matches!(tag(el).as_bytes(), [b'h', b'2'..=b'6'])
}

/// The template's slots, with what the document has in them.
fn slots(world: &dyn World) -> Option<Vec<Slot>> {
    let declared = dress::file(world, "typst.toml")?;
    let mut config = Config::default();
    config.add_declarations(&declared).ok()?;
    let main = world.source(world.main()).ok()?;
    let slots = Document::open(main.text().to_owned(), config).slots();
    (!slots.is_empty()).then_some(slots)
}

fn body(root: &mut HtmlElement) -> Option<&mut HtmlElement> {
    root.children.make_mut().iter_mut().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == "body" => Some(e),
        _ => None,
    })
}

/// Where in the main file the first of `el` that was written there is.
fn first_place(el: &HtmlElement, world: &dyn World) -> Option<usize> {
    let place = |span: Span| {
        (span.id() == Some(world.main()))
            .then(|| world.range(span))
            .flatten()
            .map(|r| r.start)
    };
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) => first_place(e, world).or_else(|| place(e.span)),
        HtmlNode::Text(_, span) => place(*span),
        _ => None,
    })
}
