// SPDX-License-Identifier: AGPL-3.0-or-later
//! The styles a document made for itself (#305), in the exports that start
//! from Typst's HTML. Typst leaves a font, a size, a colour and a box out
//! of that, so there each style is read as one that says how it looks in
//! HTML. For Word it says only which it is, and the file has Word's own
//! style of that name, to be changed there like any other.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::OnceLock;

use quoin_source::{OwnStyle, PLAIN, STYLES_FILE, StyleLook, StyleSide, own_styles, style_label};
use typst::syntax::{FileId, Source, VirtualRoot};
use typst_html::{HtmlAttr, HtmlElement, HtmlNode};

use crate::dom::{attr, escape, is_block, tag};
use crate::file_name;

/// What the class of words in a style starts with, for Word.
const CLASS: &str = "quoin-own-";

/// The room between a box and what is in it, in CSS.
const ROOM: &str = "0.7em";

/// How far to the left of the others a first line starts, in CSS.
const HANGS: &str = "text-indent: -";

/// How a style is said in the HTML.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum As {
    /// By its name alone, which Word has a style for.
    Name,
    /// By how it looks, in a document whose text is so many points high.
    Look(f64),
}

/// The styles' file as an export reads it.
pub(crate) struct StandIn {
    how: As,
    read: OnceLock<Source>,
}

impl StandIn {
    pub(crate) fn new(how: As) -> Self {
        Self {
            how,
            read: OnceLock::new(),
        }
    }

    /// `source`, or the styles in it as they are said in the HTML when it
    /// is their file.
    pub(crate) fn read(&self, id: FileId, source: Source) -> Source {
        if *id.root() != VirtualRoot::Project || file_name(id) != STYLES_FILE {
            return source;
        }
        self.read
            .get_or_init(|| {
                // After the rest of the file, so they take the place of its own.
                let mut text = source.text().to_string();
                for style in own_styles(&text) {
                    if let Some(look) = &style.look {
                        let html = self.html(&style, look);
                        let _ = write!(text, "\n#let {}(body) = {html}", style.name);
                    }
                }
                Source::new(id, text)
            })
            .clone()
    }

    fn html(&self, style: &OwnStyle, look: &StyleLook) -> String {
        let name = &style.name;
        let elem = |tag: &str, class: Option<&str>, css: &str, inside: &str| {
            let class = class.map(|c| format!("class: \"{c}\", "));
            let css = match css {
                "" => String::new(),
                css => format!("style: \"{css}\", "),
            };
            let class = class.unwrap_or_default();
            format!("html.elem(\"{tag}\", attrs: ({class}{css}), {inside})")
        };
        let outer = if style.paragraph { "div" } else { "span" };
        let As::Look(size) = self.how else {
            return elem(outer, Some(&format!("{CLASS}{name}")), "", "body");
        };
        let words = StyleLook {
            small_caps: look.small_caps,
            underline: look.underline,
            strike: look.strike,
            highlight: look.highlight,
            ..StyleLook::default()
        };
        let mut out = words.typst(false);
        let css: Vec<String> = letters(look, size).collect();
        if !css.is_empty() {
            out = elem("span", None, &css.join("; "), &out);
        }
        // On its own, as every writer of an export reads one.
        if let Some(colour) = &look.colour {
            out = elem("span", None, &format!("color: {colour}"), &out);
        }
        if !style.paragraph {
            return elem(outer, Some(name), "", &out);
        }
        if let Some(side) = look.align {
            let side = match side {
                StyleSide::Center => "center",
                StyleSide::Right => "right",
            };
            out = elem("div", None, &format!("text-align: {side}"), &out);
        }
        let left = look.indent.map(|cm| format!(" {cm}cm"));
        let mut css = vec![format!(
            "margin: 1em 0 1em{}",
            left.as_deref().unwrap_or(" 0")
        )];
        let set_in = look.fill.is_some() || look.bar.is_some();
        if set_in {
            css.push(format!("padding: {ROOM}"));
        }
        if let Some(cm) = look.hang {
            let room = if set_in { ROOM } else { "0em" };
            css.push(format!("padding-left: calc({room} + {cm}cm)"));
            css.push(format!("{HANGS}{cm}cm"));
        }
        css.extend(look.fill.iter().map(|c| format!("background: {c}")));
        css.extend((look.bar.iter()).map(|c| format!("border-left: 2pt solid {c}")));
        elem(outer, Some(name), &css.join("; "), &out)
    }
}

/// A font's name with nothing in it that would end it in CSS or in Typst.
fn plain_font(font: &str) -> Option<&str> {
    (!font.is_empty()).then_some(font).filter(|f| {
        f.chars()
            .all(|c| c.is_alphanumeric() || " -.&+".contains(c))
    })
}

/// `el` in `style`, for Word.
pub(crate) fn named(el: &HtmlElement, style: &OwnStyle) -> HtmlElement {
    let mut out = HtmlElement::new(typst_html::tag::div);
    let class = format!("{CLASS}{}", style.name);
    out.attrs.push(HtmlAttr::constant("class"), class);
    out.children.push(HtmlNode::Element(el.clone()));
    out
}

/// Whether anything in `el` is in `style`.
pub(crate) fn uses(el: &HtmlElement, style: &OwnStyle) -> bool {
    let class = attr(el, "class").and_then(|c| c.strip_prefix(CLASS));
    class == Some(style.name.as_str())
        || el
            .children
            .iter()
            .any(|c| matches!(c, HtmlNode::Element(inside) if uses(inside, style)))
}

/// What `el`, in `style`, stands in when it holds more than a paragraph
/// (#454): one box round all of it, where a style on each block would be
/// a box each, or none.
pub(crate) fn round<'a>(el: &HtmlElement, style: &'a OwnStyle) -> Option<&'a StyleLook> {
    fn blocks(el: &HtmlElement) -> (usize, bool) {
        let inside = el.children.iter().filter_map(|c| match c {
            HtmlNode::Element(e) => Some(e),
            _ => None,
        });
        inside.fold((0, false), |(many, other), e| {
            let (more, odd) = match tag(e).as_str() {
                "p" => (1, false),
                "div" | "span" => blocks(e),
                _ => (usize::from(is_block(e)), is_block(e)),
            };
            (many + more, other || odd)
        })
    }
    let look = style.look.as_ref();
    let look = look.filter(|l| style.paragraph && (l.fill.is_some() || l.bar.is_some()))?;
    let (many, other) = blocks(el);
    (many > 1 || other).then_some(look)
}

/// The box that a style of the document's own puts round `el`, as
/// [`StandIn`] says it in CSS: its name, and how it looks.
pub(crate) fn drawn(el: &HtmlElement) -> Option<(&str, StyleLook)> {
    let (name, css) = (attr(el, "class")?, attr(el, "style")?);
    let said = |of: &str| {
        let mut parts = css.split("; ").filter_map(|p| p.split_once(": "));
        parts.find(|(k, _)| *k == of).map(|(_, v)| v)
    };
    let look = StyleLook {
        fill: said("background").map(str::to_owned),
        bar: (said("border-left")).and_then(|b| Some(b.strip_prefix("2pt solid ")?.to_owned())),
        indent: (said("margin"))
            .and_then(|m| m.rsplit(' ').next()?.strip_suffix("cm")?.parse().ok()),
        ..StyleLook::default()
    };
    let boxed = said("padding") == Some(ROOM) && (look.fill.is_some() || look.bar.is_some());
    boxed.then_some((name, look))
}

/// What is left of `look` for each paragraph in such a box.
fn within(look: &StyleLook) -> StyleLook {
    StyleLook {
        fill: None,
        bar: None,
        indent: None,
        ..look.clone()
    }
}

/// Whether the words in a box that looks like `look` are as any others.
pub(crate) fn is_plain_within(look: &StyleLook) -> bool {
    within(look) == StyleLook::default()
}

/// How much further in the lines of `el` after the first are, in centimetres.
pub(crate) fn hang(el: &HtmlElement) -> Option<f64> {
    let (_, after) = attr(el, "style")?.split_once(HANGS)?;
    after.split_once("cm")?.0.parse().ok()
}

/// How far in from the left `el` is, in centimetres.
pub(crate) fn left(el: &HtmlElement) -> Option<f64> {
    let (_, sides) = attr(el, "style")?.split_once("margin: 1em 0 1em ")?;
    let (cm, _) = sides.split(';').next()?.split_once("cm")?;
    cm.parse().ok().filter(|cm| *cm > 0.0)
}

/// Has `el` look like `style` in a web page whose text is `points` high.
pub(crate) fn dress(el: &mut HtmlElement, style: &OwnStyle, points: f64) {
    let Some(look) = &style.look else { return };
    if attr(el, "style").is_none() {
        let css = letters(look, points).chain(look.colour.iter().map(|c| format!("color: {c}")));
        let css: Vec<String> = css.collect();
        el.attrs.push(HtmlAttr::constant("style"), css.join("; "));
    }
}

/// The CSS of the font, the size and the weight in `look`, where the text is
/// `points` high.
fn letters(look: &StyleLook, points: f64) -> impl Iterator<Item = String> {
    let font = look.font.as_deref().and_then(plain_font);
    let font = font.map(|f| format!("font-family: '{f}'"));
    let size = look.size.map(|s| format!("font-size: {:.2}em", s / points));
    let bold = look.bold.then(|| "font-weight: bold".to_owned());
    let italic = look.italic.then(|| "font-style: italic".to_owned());
    [font, size, bold, italic].into_iter().flatten()
}

/// Which of `styles` the words in `el` have, for Word.
pub(crate) fn of(el: &HtmlElement, styles: &[OwnStyle]) -> Option<usize> {
    let name = attr(el, "class")?.strip_prefix(CLASS)?;
    styles.iter().position(|s| s.name == name)
}

/// What Word calls the style `name` in its files.
pub(crate) fn word_id(name: &str) -> String {
    format!("Own-{}", escape(name))
}

/// What Word calls the style of the words in a box that `name` makes.
pub(crate) fn word_id_within(name: &str) -> String {
    format!("{}-within", word_id(name))
}

/// `sheet`, Word's styles, with the document's own at its end, and one for
/// the words in a box for those of them in `boxes`.
pub(crate) fn in_word(sheet: &str, styles: &[OwnStyle], boxes: &BTreeSet<usize>) -> String {
    const END: &str = "</w:styles>";
    let Some(at) = sheet.rfind(END) else {
        return sheet.to_string();
    };
    let small = sheet.to_lowercase();
    // One that says none comes after itself, in Word too.
    let next = |style: &OwnStyle| {
        let id = match style.next.as_deref()? {
            PLAIN => "Normal".to_string(),
            next => {
                let there = |s: &&OwnStyle| s.name == next && s.paragraph && s.look.is_some();
                word_id(&styles.iter().find(there)?.name)
            }
        };
        Some(format!("<w:next w:val=\"{id}\"/>"))
    };
    let mut own = String::new();
    for (n, style) in styles.iter().enumerate() {
        let Some(look) = &style.look else { continue };
        let mut label = escape(&style_label(&style.name));
        if small.contains(&format!("<w:name w:val=\"{}\"/>", label.to_lowercase())) {
            label.push_str(" (own)");
        }
        let id = word_id(&style.name);
        let (kind, base) = match style.paragraph {
            true => ("paragraph", "<w:basedOn w:val=\"Normal\"/>"),
            false => ("character", ""),
        };
        let after = next(style).filter(|_| style.paragraph).unwrap_or_default();
        let _ = write!(
            own,
            "<w:style w:type=\"{kind}\" w:customStyle=\"1\" w:styleId=\"{id}\"><w:name w:val=\"{label}\"/>{base}{after}<w:qFormat/>"
        );
        if style.paragraph {
            let _ = write!(own, "<w:pPr>{}</w:pPr>", paragraph(look));
        }
        let _ = writeln!(own, "<w:rPr>{}</w:rPr></w:style>", run(look));
        if boxes.contains(&n) {
            let id = word_id_within(&style.name);
            let look = within(look);
            let _ = writeln!(
                own,
                "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"{id}\"><w:name w:val=\"{label} (words in a box)\"/>{base}<w:qFormat/><w:pPr>{}</w:pPr><w:rPr>{}</w:rPr></w:style>",
                paragraph(&look),
                run(&look)
            );
        }
    }
    format!("{}{own}{}", &sheet[..at], &sheet[at..])
}

/// Six digits for Word from `#rrggbb`.
pub(crate) fn digits(colour: &str) -> String {
    escape(&colour.trim_start_matches('#').to_uppercase())
}

/// The settings of a paragraph in it, in the order Word wants them.
fn paragraph(look: &StyleLook) -> String {
    let mut out = String::new();
    if let Some(bar) = &look.bar {
        let _ = write!(
            out,
            "<w:pBdr><w:left w:val=\"single\" w:sz=\"16\" w:space=\"8\" w:color=\"{}\"/></w:pBdr>",
            digits(bar)
        );
    }
    if let Some(fill) = &look.fill {
        let _ = write!(
            out,
            "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>",
            digits(fill)
        );
    }
    if look.indent.is_some() || look.hang.is_some() {
        let twips = |cm: f64| (cm / 2.54 * 1440.0).round();
        let hang = look.hang.unwrap_or(0.0);
        let left = twips(look.indent.unwrap_or(0.0) + hang);
        let _ = write!(out, "<w:ind w:left=\"{left}\"");
        if hang > 0.0 {
            let _ = write!(out, " w:hanging=\"{}\"", twips(hang));
        }
        out.push_str("/>");
    }
    match look.align {
        Some(StyleSide::Center) => out.push_str("<w:jc w:val=\"center\"/>"),
        Some(StyleSide::Right) => out.push_str("<w:jc w:val=\"right\"/>"),
        None => {}
    }
    out
}

/// The settings of words in it, in the order Word wants them.
fn run(look: &StyleLook) -> String {
    let mut out = String::new();
    if let Some(font) = &look.font {
        let f = escape(font);
        let _ = write!(
            out,
            "<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:cs=\"{f}\"/>"
        );
    }
    for (on, xml) in [
        (look.bold, "<w:b/>"),
        (look.italic, "<w:i/>"),
        (look.small_caps, "<w:smallCaps/>"),
        (look.strike, "<w:strike/>"),
    ] {
        if on {
            out.push_str(xml);
        }
    }
    if let Some(colour) = &look.colour {
        let _ = write!(out, "<w:color w:val=\"{}\"/>", digits(colour));
    }
    if let Some(size) = look.size {
        let _ = write!(out, "<w:sz w:val=\"{}\"/>", (size * 2.0).round());
    }
    if look.highlight {
        out.push_str("<w:highlight w:val=\"yellow\"/>");
    }
    if look.underline {
        out.push_str("<w:u w:val=\"single\"/>");
    }
    out
}
