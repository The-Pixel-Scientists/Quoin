// SPDX-License-Identifier: AGPL-3.0-or-later
//! The styles a document made for itself (#305), in the exports that start
//! from Typst's HTML. Typst leaves a font, a size, a colour and a box out
//! of that, so there each style is read as one that says how it looks in
//! HTML. For Word it says only which it is, and the file has Word's own
//! style of that name, to be changed there like any other.

use std::fmt::Write as _;
use std::sync::OnceLock;

use quoin_source::{OwnStyle, STYLES_FILE, StyleLook, StyleSide, own_styles, style_label};
use typst::syntax::{FileId, Source, VirtualRoot};
use typst_html::{HtmlAttr, HtmlElement, HtmlNode};

use crate::dom::{attr, escape};
use crate::file_name;

/// What the class of words in a style starts with, for Word.
const CLASS: &str = "quoin-own-";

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
            css.push("padding: 0.7em".into());
        }
        if let Some(cm) = look.hang {
            let room = if set_in { "0.7em" } else { "0em" };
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

/// How much further in the lines of `el` after the first are, in centimetres.
pub(crate) fn hang(el: &HtmlElement) -> Option<f64> {
    let (_, after) = attr(el, "style")?.split_once(HANGS)?;
    after.split_once("cm")?.0.parse().ok()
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

/// `sheet`, Word's styles, with the document's own at its end.
pub(crate) fn in_word(sheet: &str, styles: &[OwnStyle]) -> String {
    const END: &str = "</w:styles>";
    let Some(at) = sheet.rfind(END) else {
        return sheet.to_string();
    };
    let small = sheet.to_lowercase();
    let mut own = String::new();
    for style in styles {
        let Some(look) = &style.look else { continue };
        let mut label = escape(&style_label(&style.name));
        if small.contains(&format!("<w:name w:val=\"{}\"/>", label.to_lowercase())) {
            label.push_str(" (own)");
        }
        let id = word_id(&style.name);
        let (kind, base) = match style.paragraph {
            true => (
                "paragraph",
                "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>",
            ),
            false => ("character", ""),
        };
        let _ = write!(
            own,
            "<w:style w:type=\"{kind}\" w:customStyle=\"1\" w:styleId=\"{id}\"><w:name w:val=\"{label}\"/>{base}<w:qFormat/>"
        );
        if style.paragraph {
            let _ = write!(own, "<w:pPr>{}</w:pPr>", paragraph(look));
        }
        let _ = writeln!(own, "<w:rPr>{}</w:rPr></w:style>", run(look));
    }
    format!("{}{own}{}", &sheet[..at], &sheet[at..])
}

/// Six digits for Word from `#rrggbb`.
fn digits(colour: &str) -> String {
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
