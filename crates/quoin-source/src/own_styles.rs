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
use typst_syntax::{SyntaxNode, is_ident, parse};

use crate::styles::label;
use crate::{Config, string_literal};

/// The file in the document's folder that holds its own styles.
pub const STYLES_FILE: &str = "quoin-styles.typ";

/// What a style says comes after it where that is a paragraph with no style
/// (issue #520). Nothing can be called this.
pub const PLAIN: &str = "none";

/// What the style is called whose paragraphs have no first line further in,
/// where the others do (issue #551). A block does that by itself.
pub const LEVEL: &str = "no-indent";

const HEADER: &str = "// The styles this document made for itself. Change one here, or in\n\
    // Quoin with Styles, and it changes wherever it is used.\n";

/// Words that mean something in Typst's code, so nothing can be called one.
const KEYWORDS: &[&str] = &[
    "and", "as", "auto", "break", "context", "continue", "else", "false", "for", "if", "import",
    "in", "include", "let", "none", "not", "or", "return", "set", "show", "true", "while",
];

/// What a comment after a style starts with to say which comes after it.
const NEXT: &str = "next:";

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
    /// The style of the paragraph that Return starts at the end of one in
    /// this, or [`PLAIN`]. `None` is this one again.
    pub next: Option<String>,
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
        let mut out = match self.on_dark().filter(|_| paragraph) {
            Some(c) => format!("{{ show heading: set text(fill: rgb(\"{c}\")); body }}"),
            None => "body".to_string(),
        };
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

    /// The colour of words that have a dark one behind them, which headings
    /// among them have too (issue #549).
    pub fn on_dark(&self) -> Option<String> {
        let fill = hex(self.fill.as_deref()?)?;
        let part = |at: usize| u8::from_str_radix(fill.get(at..at + 2)?, 16).ok();
        if !crate::is_dark([part(1)?, part(3)?, part(5)?]) {
            return None;
        }
        hex(self.colour.as_deref()?)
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
                Expr::CodeBlock(code) if colours_headings(code) => {
                    return Some((paragraph, look));
                }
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

/// Whether `code` is `{ show heading: set text(fill: ..); body }`.
fn colours_headings(code: ast::CodeBlock) -> bool {
    let mut parts = code.body().exprs();
    let (Some(Expr::ShowRule(rule)), Some(Expr::Ident(body)), None) =
        (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let heading = matches!(rule.selector(), Some(Expr::Ident(name)) if name.as_str() == "heading");
    heading && body.as_str() == "body" && matches!(rule.transform(), Expr::SetRule(_))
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
    for (node, at) in lets(&root) {
        let Some(binding) = node.cast::<ast::LetBinding>() else {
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
            next: note_after(source, at.end).and_then(|(_, next)| next),
        };
        // The last one of a name is the one Typst uses.
        out.retain(|(s, _)| s.name != style.name);
        out.push((style, at));
    }
    out
}

/// What is at the top of a file, each with where it is.
fn lets(root: &SyntaxNode) -> impl Iterator<Item = (&SyntaxNode, Range<usize>)> {
    let mut at = 0;
    root.children().map(move |node| {
        let range = at..at + node.len();
        at = range.end;
        (node, range)
    })
}

/// The comment on the same line after a style that ends at `end`, and which
/// style it says is next: `// next: speech`.
fn note_after(source: &str, end: usize) -> Option<(Range<usize>, Option<String>)> {
    let line = source[end..].lines().next()?;
    let start = end + line.find(|c: char| c != ' ')?;
    let note = &source[start..end + line.len()];
    let words = note.strip_prefix("//")?;
    let next = words.trim_start().strip_prefix(NEXT);
    let next = next.and_then(|n| n.split_whitespace().next());
    let next = next.filter(|n| *n == PLAIN || is_ident(n));
    Some((start..start + note.len(), next.map(str::to_owned)))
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

/// `source`, the text of a [`STYLES_FILE`], with `next` coming after the
/// style `name`, or that style again without one.
pub fn with_next(source: &str, name: &str, next: Option<&str>) -> String {
    let found = defined(source).into_iter().find(|(s, _)| s.name == name);
    let Some((style, at)) = found.filter(|(s, _)| s.next.as_deref() != next) else {
        return source.to_string();
    };
    let mut rest = &source[at.end..];
    // Anything else that the line says is kept.
    let mut kept = "";
    if let Some((note, was)) = note_after(source, at.end) {
        rest = &source[note.end..];
        kept = &source[note];
        if was.is_some() {
            kept = kept[2..].find("//").map_or("", |n| &kept[n + 2..]);
        }
    }
    let mut line = source[..at.end].to_string();
    if let Some(next) = next.filter(|n| *n != style.name) {
        line.push_str(&format!(" // {NEXT} {next}"));
    }
    if !kept.is_empty() {
        line.push(' ');
        line.push_str(kept);
    }
    line + rest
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

    /// The style that Return goes on with after a paragraph in `name`, or
    /// [`PLAIN`], where that is not `name` again.
    pub(crate) fn next_style(&self, name: &str) -> Option<&str> {
        let own = self.own_styles.iter().find(|s| s.name == name);
        let next = match own {
            Some(own) => own.next.as_deref()?,
            None => &self.next_styles.iter().find(|(s, _)| s == name)?.1,
        };
        let known = next == PLAIN || self.paragraph_styles.iter().any(|s| s == next);
        (known && next != name).then_some(next)
    }
}

/// The name a person reads for the style `name`.
pub fn style_label(name: &str) -> String {
    label(name)
}
