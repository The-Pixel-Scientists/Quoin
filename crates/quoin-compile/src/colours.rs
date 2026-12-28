// SPDX-License-Identifier: AGPL-3.0-or-later
//! The colour, the size and the language the writer gave words (issues #281,
//! #475 and #497), such
//! as `#text(fill: rgb("#b00020"))[late]`, for the exports that start from
//! Typst's HTML, which leaves them out. What a template sets for all its words
//! is not among them: a web page and a Word file have looks of their own.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use quoin_source::Language;
use typst::World;
use typst::syntax::{FileId, LinkedNode, Source, Span, ast};
use typst::visualize::Color;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode, attr as names};

use crate::dom::{attr, tag};

/// Puts words with a colour in a `span` that says so, and those with a size in
/// one of their own.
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

/// How large words are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Size {
    /// Hundredths of the size of the words round them.
    Share(u16),
    /// Hundredths of a point.
    Points(u16),
}

impl Size {
    /// `size` in hundredths, if it is one that words can have.
    fn hundredths(size: f64) -> Option<u16> {
        let size = (size * 100.0).round();
        (size >= 1.0 && size <= f64::from(u16::MAX)).then_some(size as u16)
    }

    fn read(css: &str) -> Option<Size> {
        let (number, unit) = css.split_at(css.len().checked_sub(2)?);
        let size = Self::hundredths(number.parse().ok()?)?;
        match unit {
            "em" => Some(Size::Share(size)),
            "pt" => Some(Size::Points(size)),
            _ => None,
        }
    }

    /// These words' size in points, among others that are `points` high.
    pub(crate) fn among(self, points: f64) -> f64 {
        match self {
            Size::Share(share) => points * f64::from(share) / 100.0,
            Size::Points(own) => f64::from(own) / 100.0,
        }
    }
}

/// As a web page writes it.
impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Size::Share(share) => write!(f, "{}em", f64::from(*share) / 100.0),
            Size::Points(points) => write!(f, "{}pt", f64::from(*points) / 100.0),
        }
    }
}

/// The size a `span` from [`settle`] gives its words.
pub(crate) fn size_of(el: &HtmlElement) -> Option<Size> {
    Size::read(attr(el, "style")?.strip_prefix("font-size: ")?)
}

/// The language a `span` from [`settle`] says its words are in.
pub(crate) fn language_of(el: &HtmlElement) -> Option<Language> {
    Language::new(attr(el, "lang")?)
}

/// `colour` for a file that wants its letters large.
pub(crate) fn digits(colour: [u8; 6]) -> String {
    String::from_utf8_lossy(&colour).to_uppercase()
}

/// What the writer said of some words.
#[derive(Default, PartialEq)]
struct Look {
    /// As `#rrggbb`.
    colour: Option<String>,
    size: Option<Size>,
    language: Option<Language>,
}

impl Look {
    /// How many elements say so, one in another.
    fn deep(&self) -> usize {
        let says = [
            self.colour.is_some(),
            self.size.is_some(),
            self.language.is_some(),
        ];
        says.into_iter().filter(|s| *s).count()
    }
}

/// Puts `node` at the end of what is `deep` elements down in `el`.
fn join(el: &mut HtmlElement, deep: usize, node: HtmlNode) {
    if deep > 0
        && let Some(HtmlNode::Element(inner)) = el.children.make_mut().last_mut()
    {
        return join(inner, deep - 1, node);
    }
    el.children.push(node);
}

struct Colours<'a> {
    world: &'a dyn World,
    /// The files that set a colour, a size or a language somewhere.
    sources: HashMap<FileId, Option<Source>>,
}

impl Colours<'_> {
    fn inside(&mut self, el: &mut HtmlElement) {
        if matches!(tag(el).as_str(), "head" | "math" | "svg" | "pre") {
            return;
        }
        let mut out: Vec<HtmlNode> = Vec::with_capacity(el.children.len());
        // The look of the last of `out`, when it is one of ours.
        let mut last = Look::default();
        for mut node in std::mem::take(&mut el.children) {
            let look = match &mut node {
                HtmlNode::Text(_, span) => self.at(*span),
                HtmlNode::Element(child) => {
                    self.inside(child);
                    Look::default()
                }
                _ => Look::default(),
            };
            if look == Look::default() {
                out.push(node);
                last = look;
                continue;
            }
            if last == look
                && let Some(HtmlNode::Element(before)) = out.last_mut()
            {
                join(before, look.deep() - 1, node);
                continue;
            }
            // Each on its own, as every writer of an export reads one.
            if let Some(size) = look.size {
                node = says(names::style, &format!("font-size: {size}"), node);
            }
            if let Some(colour) = &look.colour {
                node = says(names::style, &format!("color: {colour}"), node);
            }
            if let Some(language) = look.language {
                node = says(names::lang, language.code(), node);
            }
            out.push(node);
            last = look;
        }
        el.children = out.into_iter().collect();
    }

    /// The look of the words written at `span`.
    fn at(&mut self, span: Span) -> Look {
        self.read(span).unwrap_or_default()
    }

    fn read(&mut self, span: Span) -> Option<Look> {
        let id = span.id()?;
        let world = self.world;
        let source = self
            .sources
            .entry(id)
            .or_insert_with(|| {
                let source = world.source(id).ok()?;
                let text = source.text();
                // Every document says its own language in a rule.
                let calls = text.match_indices("text(lang");
                let spoken = calls.filter(|(at, _)| !text[..*at].ends_with("set "));
                let said = text.contains("fill") || text.contains("size");
                (said || spoken.count() > 0).then_some(source)
            })
            .as_ref()?;
        let leaf = source.find(span)?;
        let above = std::iter::successors(Some(leaf), |n: &LinkedNode| n.parent().cloned());
        let mut colour = None;
        let mut sizes = Vec::new();
        let mut language = None;
        for node in above {
            let Some(call) = node.cast::<ast::FuncCall>() else {
                continue;
            };
            if !matches!(call.callee(), ast::Expr::Ident(name) if name.as_str() == "text") {
                continue;
            }
            for arg in call.args().items() {
                let ast::Arg::Named(named) = arg else {
                    continue;
                };
                match named.name().as_str() {
                    // The nearest one says, also when it cannot be read here.
                    "fill" if colour.is_none() => {
                        colour = Some(self::colour(named.expr(), world));
                    }
                    "size" => sizes.push(size(named.expr())),
                    "lang" if language.is_none() => {
                        language = Some(match named.expr() {
                            ast::Expr::Str(code) => Language::new(&code.get()),
                            _ => None,
                        });
                    }
                    _ => {}
                }
            }
        }
        Some(Look {
            colour: colour.flatten(),
            size: together(&sizes),
            language: language.flatten(),
        })
    }
}

/// `node` in a `span` that has `value` for `name`.
fn says(name: HtmlAttr, value: &str, node: HtmlNode) -> HtmlNode {
    let mut words = HtmlElement::new(typst_html::tag::span);
    words.attrs.push(name, value);
    words.children.push(node);
    HtmlNode::Element(words)
}

/// The size that `sizes`, from the inside out, come to. `None` when it is no
/// other than that of the words round them, or cannot be read here.
fn together(sizes: &[Option<Size>]) -> Option<Size> {
    let mut share = 1.0;
    for size in sizes {
        match (*size)? {
            Size::Share(of) => share *= f64::from(of) / 100.0,
            // What is outside this one has no more say.
            Size::Points(points) => {
                return Size::hundredths(share * f64::from(points) / 100.0).map(Size::Points);
            }
        }
    }
    let share = Size::hundredths(share).filter(|s| *s != 100);
    share.map(Size::Share)
}

/// The size `expr` is. `None` for one that has to be worked out.
fn size(expr: ast::Expr) -> Option<Size> {
    let ast::Expr::Numeric(number) = expr else {
        return None;
    };
    let (number, unit) = number.get();
    let (make, points): (fn(u16) -> Size, _) = match unit {
        ast::Unit::Em => (Size::Share, number),
        ast::Unit::Pt => (Size::Points, number),
        ast::Unit::Mm => (Size::Points, number * 72.0 / 25.4),
        ast::Unit::Cm => (Size::Points, number * 72.0 / 2.54),
        ast::Unit::In => (Size::Points, number * 72.0),
        _ => return None,
    };
    Size::hundredths(points).map(make)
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
