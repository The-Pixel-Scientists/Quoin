//! Styles a document makes for itself: how each looks, read from and
//! written to a file of its own, `quoin-styles.typ`. Every file of the
//! document takes the ones it uses from there, so changing one changes the
//! words in it everywhere.
//!
//! A style is plain Typst, a function that takes one content block. One for
//! a whole paragraph is a `block`, and any other is for words.

use std::ops::Range;

use serde::{Deserialize, Serialize};
use typst_syntax::ast::{self, AstNode, Expr};
use typst_syntax::{LinkedNode, is_ident, parse};

use crate::styles::label;
use crate::{Config, string_literal};

/// The file in the document's folder that holds its own styles.
pub const STYLES_FILE: &str = "quoin-styles.typ";

const HEADER: &str = "// The styles this document made for itself. Change one here, or in\n\
    // Quoin with Styles, and it changes wherever it is used.\n";

/// Words that mean something in Typst's code, so nothing can be called one.
const KEYWORDS: &[&str] = &[
    "and", "as", "auto", "break", "context", "continue", "else", "false", "for", "if", "import",
    "in", "include", "let", "none", "not", "or", "return", "set", "show", "true", "while",
];

/// The side a style's words go to, where that is not the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StyleSide {
    Center,
    Right,
}

/// How a style looks: what differs from the words around it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StyleLook {
    pub font: Option<String>,
    /// In points.
    pub size: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub small_caps: bool,
    pub highlight: bool,
    /// The colour of the words, as `#rrggbb`.
    pub colour: Option<String>,
    // The rest is for paragraphs.
    pub align: Option<StyleSide>,
    /// The colour behind the paragraph.
    pub fill: Option<String>,
    /// The colour of a line down its left side.
    pub bar: Option<String>,
    /// How far in it is from the left, in centimetres.
    pub indent: Option<f64>,
    /// How much further in the lines after the first are, in centimetres
    /// (issue #435).
    pub hang: Option<f64>,
}

/// One of the document's own styles.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnStyle {
    /// The function's name.
    pub name: String,
    /// For a whole paragraph, not some words in one.
    pub paragraph: bool,
    /// `None` when other Typst than Quoin writes says how it looks.
    pub look: Option<StyleLook>,
}

/// `text` as `#rrggbb` in small letters, if it is a colour.
fn hex(text: &str) -> Option<String> {
    let digits = text.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

/// A number from `least` to `most`, with no more than two decimals.
fn within(n: Option<f64>, least: f64, most: f64) -> Option<f64> {
    n.filter(|n| n.is_finite())
        .map(|n| (n.clamp(least, most) * 100.0).round() / 100.0)
}

impl StyleLook {
    /// The Typst that shows `body` this way.
    pub fn typst(&self, paragraph: bool) -> String {
        let colour = |c: &Option<String>| Some(format!("rgb(\"{}\")", hex(c.as_deref()?)?));
        let mut out = "body".to_string();
        for (on, call) in [
            (self.small_caps, "smallcaps"),
            (self.underline, "underline"),
            (self.strike, "strike"),
            (self.highlight, "highlight"),
        ] {
            if on {
                out = format!("{call}({out})");
            }
        }
        let mut text = Vec::new();
        if let Some(font) = self.font.as_deref().map(str::trim)
            && !font.is_empty()
        {
            text.push(format!("font: {}", string_literal(font)));
        }
        if let Some(size) = within(self.size, 4.0, 200.0) {
            text.push(format!("size: {size}pt"));
        }
        if self.bold {
            text.push("weight: \"bold\"".into());
        }
        if self.italic {
            text.push("style: \"italic\"".into());
        }
        if let Some(c) = colour(&self.colour) {
            text.push(format!("fill: {c}"));
        }
        if !text.is_empty() {
            out = format!("text({}, {out})", text.join(", "));
        }
        if !paragraph {
            return out;
        }
        if let Some(side) = self.align {
            let side = match side {
                StyleSide::Center => "center",
                StyleSide::Right => "right",
            };
            out = format!("align({side}, {out})");
        }
        if let Some(hang) = within(self.hang, 0.0, 10.0).filter(|h| *h > 0.0) {
            // Words are a paragraph, which hangs, where one ends after them.
            out = format!("{{ set par(hanging-indent: {hang}cm); {out}; parbreak() }}");
        }
        let mut around = vec!["width: 100%".to_string()];
        let (fill, bar) = (colour(&self.fill), colour(&self.bar));
        if fill.is_some() || bar.is_some() {
            around.push("inset: 8pt".into());
        }
        around.extend(fill.map(|c| format!("fill: {c}")));
        around.extend(bar.map(|c| format!("stroke: (left: 2pt + {c})")));
        out = format!("block({}, {out})", around.join(", "));
        match within(self.indent, 0.0, 10.0).filter(|i| *i > 0.0) {
            Some(indent) => format!("pad(left: {indent}cm, {out})"),
            None => out,
        }
    }

    /// Reads what [`StyleLook::typst`] writes, for a paragraph or for words.
    /// `None` for any other Typst, which may say more than this holds.
    fn read(expr: Expr) -> Option<(bool, Self)> {
        let mut look = Self::default();
        let paragraph = is_block(expr);
        let mut at = expr;
        loop {
            let call = match at {
                Expr::Ident(name) if name.as_str() == "body" => return Some((paragraph, look)),
                Expr::FuncCall(call) => call,
                Expr::CodeBlock(code) if look.hang.is_none() => {
                    let mut parts = code.body().exprs();
                    let (Some(Expr::SetRule(rule)), Some(rest), Some(Expr::FuncCall(last)), None) =
                        (parts.next(), parts.next(), parts.next(), parts.next())
                    else {
                        return None;
                    };
                    called(last).filter(|name| name == "parbreak")?;
                    look.hang = Some(hanging(rule)?);
                    at = rest;
                    continue;
                }
                _ => return None,
            };
            let name = called(call)?;
            let mut named = Vec::new();
            let mut given = Vec::new();
            for arg in call.args().items() {
                match arg {
                    ast::Arg::Named(n) => named.push((n.name().as_str().to_string(), n.expr())),
                    ast::Arg::Pos(e) => given.push(e),
                    ast::Arg::Spread(_) => return None,
                }
            }
            let next = given.pop()?;
            match name.as_str() {
                "smallcaps" => look.small_caps = true,
                "underline" => look.underline = true,
                "strike" => look.strike = true,
                "highlight" => look.highlight = true,
                "text" => {
                    for (key, value) in named.drain(..) {
                        match (key.as_str(), value) {
                            ("font", Expr::Str(s)) => look.font = Some(s.get().to_string()),
                            ("size", value) => look.size = Some(length(value, ast::Unit::Pt)?),
                            ("weight", Expr::Str(s)) if s.get() == "bold" => look.bold = true,
                            ("style", Expr::Str(s)) if s.get() == "italic" => look.italic = true,
                            ("fill", value) => look.colour = Some(rgb(value)?),
                            _ => return None,
                        }
                    }
                }
                "align" => {
                    look.align = match given.pop()? {
                        Expr::Ident(side) if side.as_str() == "center" => Some(StyleSide::Center),
                        Expr::Ident(side) if side.as_str() == "right" => Some(StyleSide::Right),
                        _ => return None,
                    };
                }
                "block" => {
                    for (key, value) in named.drain(..) {
                        match key.as_str() {
                            "width" | "inset" => {}
                            "fill" => look.fill = Some(rgb(value)?),
                            "stroke" => look.bar = Some(left_line(value)?),
                            _ => return None,
                        }
                    }
                }
                "pad" => match named.pop() {
                    Some((key, value)) if key == "left" => {
                        look.indent = Some(length(value, ast::Unit::Cm)?);
                    }
                    _ => return None,
                },
                _ => return None,
            }
            if !named.is_empty() || !given.is_empty() {
                return None;
            }
            at = next;
        }
    }
}

/// The name of the function `call` calls, when it is a plain name.
fn called(call: ast::FuncCall) -> Option<String> {
    match call.callee() {
        Expr::Ident(name) => Some(name.as_str().to_string()),
        _ => None,
    }
}

/// Whether `expr` makes a paragraph of its own and not words in one.
fn is_block(expr: Expr) -> bool {
    match expr {
        Expr::FuncCall(call) => {
            called(call).is_some_and(|n| ["block", "pad", "align"].contains(&n.as_str()))
        }
        _ => false,
    }
}

fn length(expr: Expr, unit: ast::Unit) -> Option<f64> {
    match expr {
        Expr::Numeric(n) if n.get().1 == unit => Some(n.get().0),
        _ => None,
    }
}

/// The length in `set par(hanging-indent: 1.27cm)`.
fn hanging(rule: ast::SetRule) -> Option<f64> {
    let mut args = rule.args().items();
    match (rule.target(), args.next()?, args.next()) {
        (Expr::Ident(par), ast::Arg::Named(n), None)
            if par.as_str() == "par" && n.name().as_str() == "hanging-indent" =>
        {
            length(n.expr(), ast::Unit::Cm)
        }
        _ => None,
    }
}

/// `rgb("#rrggbb")`.
fn rgb(expr: Expr) -> Option<String> {
    let Expr::FuncCall(call) = expr else {
        return None;
    };
    let mut args = call.args().items();
    match (called(call)?.as_str(), args.next()?, args.next()) {
        ("rgb", ast::Arg::Pos(Expr::Str(s)), None) => hex(&s.get()),
        _ => None,
    }
}

/// The colour of `(left: 2pt + rgb("#rrggbb"))`.
fn left_line(expr: Expr) -> Option<String> {
    let Expr::Dict(sides) = expr else {
        return None;
    };
    let mut items = sides.items();
    match (items.next()?, items.next()) {
        (ast::DictItem::Named(side), None) if side.name().as_str() == "left" => match side.expr() {
            Expr::Binary(sum) if sum.op() == ast::BinOp::Add => rgb(sum.rhs()),
            _ => None,
        },
        _ => None,
    }
}

/// `expr` as it was written.
fn text_of(expr: Expr) -> String {
    expr.to_untyped().full_text().into()
}

/// Whether two pieces of Typst differ in nothing but spaces and capitals,
/// which mean nothing in a colour or in a font's name.
fn alike(a: &str, b: &str) -> bool {
    let letters = |s: &str| -> String {
        let kept = s.chars().filter(|c| !c.is_whitespace());
        kept.flat_map(char::to_lowercase).collect()
    };
    letters(a) == letters(b)
}

/// The styles `source`, the text of a [`STYLES_FILE`], defines, and where.
fn defined(source: &str) -> Vec<(OwnStyle, Range<usize>)> {
    let root = parse(source);
    let mut out: Vec<(OwnStyle, Range<usize>)> = Vec::new();
    for node in LinkedNode::new(&root).children() {
        let Some(binding) = node.get().cast::<ast::LetBinding>() else {
            continue;
        };
        let (ast::LetBindingKind::Closure(name), Some(Expr::Closure(function))) =
            (binding.kind(), binding.init())
        else {
            continue;
        };
        let params: Vec<_> = function.params().children().collect();
        if !matches!(params[..], [ast::Param::Pos(_)]) {
            continue;
        }
        let body = function.body();
        // Only one that Quoin would write the same way, so that changing it
        // loses nothing, such as a width or a comment.
        let read = StyleLook::read(body)
            .filter(|(paragraph, look)| alike(&look.typst(*paragraph), &text_of(body)));
        let style = OwnStyle {
            name: name.as_str().to_string(),
            paragraph: read.as_ref().map_or(is_block(body), |r| r.0),
            look: read.map(|r| r.1),
        };
        // The last one of a name is the one Typst uses.
        out.retain(|(s, _)| s.name != style.name);
        out.push((style, node.range()));
    }
    out
}

/// The styles `source`, the text of a [`STYLES_FILE`], defines.
pub fn own_styles(source: &str) -> Vec<OwnStyle> {
    defined(source)
        .into_iter()
        .map(|(style, _)| style)
        .collect()
}

/// `source`, the text of a [`STYLES_FILE`] or nothing, with the style `name`
/// looking like `look`: changed where it is there, or else added.
pub fn with_style(source: &str, name: &str, paragraph: bool, look: &StyleLook) -> String {
    let define = format!("let {name}(body) = {}", look.typst(paragraph));
    if let Some((_, at)) = defined(source).into_iter().find(|(s, _)| s.name == name) {
        return format!("{}{define}{}", &source[..at.start], &source[at.end..]);
    }
    let before = match source.trim_end() {
        "" => HEADER.trim_end(),
        there => there,
    };
    let gap = if source.trim().is_empty() {
        "\n\n"
    } else {
        "\n"
    };
    format!("{before}{gap}#{define}\n")
}

/// The function's name for a style a person calls `words`: `Key finding` is
/// `key-finding`, and reads the same way back. `None` when there is nothing
/// in it that Typst takes in a name.
pub fn style_name(words: &str) -> Option<String> {
    let mut out = String::new();
    for word in words.split(|c: char| !c.is_alphanumeric()) {
        let word: String = word
            .chars()
            .filter(|c| is_ident(&format!("a{c}")))
            .collect();
        if word.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word);
    }
    // "KPI note" keeps its capitals.
    let mut letters = out.chars();
    let first = letters.next()?;
    if !letters.next().is_some_and(char::is_uppercase) {
        out = first.to_lowercase().chain(out.chars().skip(1)).collect();
    }
    if !is_ident(&out) || KEYWORDS.contains(&out.as_str()) {
        out = format!("style-{out}");
    }
    is_ident(&out).then_some(out)
}

impl Config {
    /// Adds the styles that `source`, the text of the document's
    /// [`STYLES_FILE`], defines.
    pub fn add_own_styles(&mut self, source: &str) {
        for style in own_styles(source) {
            let (names, others) = match style.paragraph {
                true => (&mut self.paragraph_styles, &mut self.character_styles),
                false => (&mut self.character_styles, &mut self.paragraph_styles),
            };
            others.retain(|n| *n != style.name);
            for list in [names, &mut self.template_functions] {
                if !list.contains(&style.name) {
                    list.push(style.name.clone());
                }
            }
            self.own_styles.retain(|s| s.name != style.name);
            self.own_styles.push(style);
        }
    }
}

/// The name a person reads for the style `name`.
pub fn style_label(name: &str) -> String {
    label(name)
}
