// SPDX-License-Identifier: AGPL-3.0-or-later
//! The colour the writer gave words (issue #281), such as
//! `#text(fill: rgb("#b00020"))[late]`, for the exports that start from
//! Typst's HTML, which leaves it out. The colours a template sets are not
//! among them: a web page and a Word file have looks of their own.

use std::collections::HashMap;
use std::str::FromStr;

use typst::World;
use typst::syntax::{FileId, LinkedNode, Source, Span, ast};
use typst::visualize::Color;
use typst_html::{HtmlDocument, HtmlElement, HtmlNode, attr as names};

use crate::dom::{attr, tag};

/// Puts words with a colour in a `span` that says so.
pub(crate) fn settle(document: &mut HtmlDocument, world: &dyn World) {
    let mut colours = Colours {
        world,
        sources: HashMap::new(),
    };
    colours.inside(document.root_mut());
}

/// The colour a `span` from [`settle`] gives its words, as six digits.
pub(crate) fn of(el: &HtmlElement) -> Option<[u8; 6]> {
    let css = attr(el, "style")?;
    let hex = css.strip_prefix("color: #")?.as_bytes();
    hex.try_into().ok()
}

/// `colour` for a file that wants its letters large.
pub(crate) fn digits(colour: [u8; 6]) -> String {
    String::from_utf8_lossy(&colour).to_uppercase()
}

struct Colours<'a> {
    world: &'a dyn World,
    /// The files that set a colour somewhere.
    sources: HashMap<FileId, Option<Source>>,
}

impl Colours<'_> {
    fn inside(&mut self, el: &mut HtmlElement) {
        if matches!(tag(el).as_str(), "head" | "math" | "svg" | "pre") {
            return;
        }
        let mut out: Vec<HtmlNode> = Vec::with_capacity(el.children.len());
        // The colour of the last of `out`, when it is one of ours.
        let mut last: Option<String> = None;
        for mut node in std::mem::take(&mut el.children) {
            let colour = match &mut node {
                HtmlNode::Text(_, span) => self.at(*span),
                HtmlNode::Element(child) => {
                    self.inside(child);
                    None
                }
                _ => None,
            };
            let Some(colour) = colour else {
                out.push(node);
                last = None;
                continue;
            };
            if last.as_ref() == Some(&colour)
                && let Some(HtmlNode::Element(before)) = out.last_mut()
            {
                before.children.push(node);
                continue;
            }
            let mut words = HtmlElement::new(typst_html::tag::span);
            words
                .attrs
                .push(names::style, format!("color: {colour}").as_str());
            words.children.push(node);
            out.push(HtmlNode::Element(words));
            last = Some(colour);
        }
        el.children = out.into_iter().collect();
    }

    /// The colour of the words written at `span`, as `#rrggbb`.
    fn at(&mut self, span: Span) -> Option<String> {
        let id = span.id()?;
        let world = self.world;
        let source = self
            .sources
            .entry(id)
            .or_insert_with(|| {
                let source = world.source(id).ok()?;
                source.text().contains("fill").then_some(source)
            })
            .as_ref()?;
        let leaf = source.find(span)?;
        let mut above = std::iter::successors(Some(leaf), |n: &LinkedNode| n.parent().cloned());
        // The nearest one says, also when it cannot be read here.
        let nearest = above.find_map(|node| {
            let call = node.cast::<ast::FuncCall>()?;
            let ast::Expr::Ident(name) = call.callee() else {
                return None;
            };
            if name.as_str() != "text" {
                return None;
            }
            call.args().items().find_map(|arg| match arg {
                ast::Arg::Named(named) if named.name().as_str() == "fill" => {
                    Some(self::colour(named.expr(), world))
                }
                _ => None,
            })
        });
        nearest.flatten()
    }
}

/// The colour `expr` names. `None` for one that has to be worked out.
fn colour(expr: ast::Expr, world: &dyn World) -> Option<String> {
    let colour = match expr {
        ast::Expr::Ident(name) => {
            let names = world.library().global.scope();
            names.get(name.as_str())?.read().clone().cast().ok()?
        }
        ast::Expr::FuncCall(call) => {
            let ast::Expr::Ident(name) = call.callee() else {
                return None;
            };
            let given: Vec<_> = call.args().items().collect();
            let number = |arg: &ast::Arg| match arg {
                ast::Arg::Pos(ast::Expr::Int(n)) => u8::try_from(n.get()).ok(),
                _ => None,
            };
            match (name.as_str(), &given[..]) {
                ("rgb", [ast::Arg::Pos(ast::Expr::Str(hex))]) => {
                    Color::from_str(hex.get().as_str()).ok()?
                }
                ("rgb", [r, g, b]) => Color::from_u8(number(r)?, number(g)?, number(b)?, 255),
                ("luma", [grey]) => {
                    let grey = number(grey)?;
                    Color::from_u8(grey, grey, grey, 255)
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    let hex = colour.to_hex();
    // Without how see-through it is, which a Word file cannot say.
    hex.get(..7).map(str::to_owned)
}
