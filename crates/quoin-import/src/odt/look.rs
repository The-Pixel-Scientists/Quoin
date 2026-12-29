// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the words and paragraphs of an OpenDocument file look, as Word says it
//! of its own (issue #565).

use std::collections::{BTreeMap, HashMap};

use roxmltree::Node;

use super::write::{escaped, twips};
use crate::xml::{attr, child, elements};

/// Settings by the name of Word's element, each whole. One more is over the
/// others where both say the same thing.
pub(super) type Look = BTreeMap<&'static str, String>;

/// `own` over what `under` says.
pub(super) fn over(own: &Look, under: &Look) -> Look {
    let mut out = under.clone();
    out.extend(own.iter().map(|(name, value)| (*name, value.clone())));
    out
}

/// A style, as the file has it.
pub(super) type StyleNode<'a> = Node<'a, 'a>;

/// The styles of a file: those with a name, and those that LibreOffice made
/// for one paragraph or a few words, which differ between the two parts.
pub(super) struct Styles<'a> {
    pub(super) named: HashMap<(&'a str, &'a str), StyleNode<'a>>,
    pub(super) made: HashMap<(&'a str, &'a str), StyleNode<'a>>,
    /// The fonts by the names that styles have for them.
    pub(super) fonts: HashMap<&'a str, String>,
    /// Tabs are counted from where the words start, and not from the margin,
    /// as they are in a file that was one of Word's.
    pub(super) tabs_from_words: bool,
}

/// The styles that stand in `parent`, by what they are for and their names.
pub(super) fn styles_in<'a>(
    parent: Option<StyleNode<'a>>,
) -> HashMap<(&'a str, &'a str), StyleNode<'a>> {
    let all = parent.into_iter().flat_map(elements);
    let named = |n: StyleNode<'a>| {
        let kind = match n.tag_name().name() {
            "style" => attr(n, "family")?,
            "list-style" => "list",
            "page-layout" => "page",
            "fill-image" => "fill",
            _ => return None,
        };
        Some(((kind, attr(n, "name")?), n))
    };
    all.filter_map(named).collect()
}

/// The part of a style that is about `what`, such as its paragraphs.
pub(super) fn part<'a>(style: StyleNode<'a>, what: &str) -> Option<StyleNode<'a>> {
    child(style, &format!("{what}-properties"))
}

/// How far `length` is, in points. A share of something else is none.
pub(super) fn points(length: &str) -> Option<f64> {
    const UNITS: [(&str, f64); 6] = [
        ("cm", 72.0 / 2.54),
        ("mm", 72.0 / 25.4),
        ("in", 72.0),
        ("pt", 1.0),
        ("pc", 12.0),
        ("px", 0.75),
    ];
    let (number, by) = (UNITS.iter()).find_map(|(u, by)| Some((length.strip_suffix(u)?, by)))?;
    let number: f64 = number.trim().parse().ok()?;
    (number.is_finite() && number.abs() < 10_000.0).then_some(number * by)
}

/// `length` as Word counts it, in twentieths of a point.
pub(super) fn in_twips(length: Option<&str>) -> Option<i64> {
    length.and_then(points).map(twips)
}

/// The six digits of a colour, and `None` for one that shows what is behind.
pub(super) fn digits(colour: Option<&str>) -> Option<&str> {
    let digits = colour?.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())).then_some(digits)
}

/// A line of a paragraph, cell or page such as `0.5pt solid #000000`, as the
/// element `side`.
pub(super) fn line(side: &str, said: &str) -> String {
    let mut words = said.split_whitespace();
    let wide = words.next().and_then(points);
    let (kind, colour) = (words.next(), digits(words.next()).unwrap_or("auto"));
    let Some(wide) = wide.filter(|w| *w > 0.0) else {
        return format!("<w:{side} w:val=\"nil\"/>");
    };
    let kind = match kind {
        Some("dotted") => "dotted",
        Some("dashed") => "dashed",
        Some("double") => "double",
        Some("none" | "hidden") => "nil",
        _ => "single",
    };
    let eighths = (wide * 8.0).round().clamp(2.0, 96.0);
    format!("<w:{side} w:val=\"{kind}\" w:sz=\"{eighths}\" w:space=\"1\" w:color=\"{colour}\"/>")
}

/// The lines at the four sides that `said` has, as Word's elements in a row.
pub(super) fn lines(said: Option<StyleNode>) -> String {
    let Some(said) = said else {
        return String::new();
    };
    let all = attr(said, "border");
    ["top", "left", "bottom", "right"]
        .iter()
        .filter_map(|side| {
            let own = attr(said, &format!("border-{side}")).or(all)?;
            Some(match own {
                "none" => format!("<w:{side} w:val=\"nil\"/>"),
                own => line(side, own),
            })
        })
        .collect()
}

impl<'a> Styles<'a> {
    pub(super) fn find(&self, family: &str, name: &str) -> Option<StyleNode<'a>> {
        let key = &(family, name);
        self.made.get(key).or_else(|| self.named.get(key)).copied()
    }

    /// Whether LibreOffice made the style `name` for one place.
    pub(super) fn is_made(&self, family: &str, name: &str) -> bool {
        self.made.contains_key(&(family, name))
    }

    /// The style `name` and those it goes on from, nearest first.
    pub(super) fn chain(&self, family: &str, name: Option<&str>) -> Vec<StyleNode<'a>> {
        let mut out = Vec::new();
        let mut next = name.and_then(|n| self.find(family, n));
        while let Some(style) = next
            && out.len() < 20
        {
            out.push(style);
            next = attr(style, "parent-style-name")
                .and_then(|n| self.named.get(&(family, n)).copied());
        }
        out
    }

    /// What the nearest style in the chain of `name` says of `what`.
    pub(super) fn said(
        &self,
        family: &str,
        name: Option<&str>,
        what: &str,
        setting: &str,
    ) -> Option<&'a str> {
        let chain = self.chain(family, name).into_iter();
        chain
            .filter_map(|s| part(s, what))
            .find_map(|p| attr(p, setting))
    }

    /// The size of the words in `style`, in points: LibreOffice says many as a
    /// share of the style before.
    fn size(&self, style: StyleNode<'a>, deep: usize) -> Option<f64> {
        let family = attr(style, "family")?;
        let said = part(style, "text").and_then(|p| attr(p, "font-size"));
        let parent = || {
            let name = attr(style, "parent-style-name")?;
            let parent = self.named.get(&(family, name))?;
            (deep < 20).then(|| self.size(*parent, deep + 1)).flatten()
        };
        match said {
            None => parent(),
            Some(said) => match said.strip_suffix('%') {
                Some(share) => Some(parent().unwrap_or(12.0) * share.parse::<f64>().ok()? / 100.0),
                None => points(said),
            },
        }
    }

    /// How the words of `style` look, by what it says itself.
    pub(super) fn words(&self, style: StyleNode<'a>) -> Look {
        let mut out = Look::new();
        let Some(said) = part(style, "text") else {
            return out;
        };
        let is = |name: &str| attr(said, name);
        let mut on = |name: &'static str, on: Option<bool>| {
            if let Some(on) = on {
                out.insert(name, format!("<w:{name} w:val=\"{}\"/>", u8::from(on)));
            }
        };
        let heavy = |w: &str| w == "bold" || w.parse().is_ok_and(|w: u32| w >= 600);
        on("b", is("font-weight").map(heavy));
        on("i", is("font-style").map(|s| s != "normal"));
        let through = is("text-line-through-style").map(|s| s != "none");
        on("strike", through);
        on("smallCaps", is("font-variant").map(|v| v == "small-caps"));
        on("caps", is("text-transform").map(|v| v == "uppercase"));
        on("vanish", is("display").map(|v| v == "none"));
        if let Some(under) = is("text-underline-style") {
            let kind = if under == "none" { "none" } else { "single" };
            out.insert("u", format!("<w:u w:val=\"{kind}\"/>"));
        }
        if let Some(size) = self.size(style, 0).filter(|_| is("font-size").is_some()) {
            let halves = (size * 2.0).round();
            out.insert("sz", format!("<w:sz w:val=\"{halves}\"/>"));
        }
        if let Some(colour) = digits(is("color")) {
            out.insert("color", format!("<w:color w:val=\"{colour}\"/>"));
        }
        if let Some(colour) = digits(is("background-color")) {
            let shade = format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{colour}\"/>");
            out.insert("shd", shade);
        }
        let font = is("font-name").and_then(|n| self.fonts.get(n).cloned());
        if let Some(font) = font.or_else(|| is("font-family").map(first_font)) {
            let font = escaped(&font);
            let fonts = format!("<w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\"/>");
            out.insert("rFonts", fonts);
        }
        if let Some(language) = is("language").filter(|l| !matches!(*l, "none" | "zxx")) {
            let country = is("country").filter(|c| *c != "none");
            let tag = country.map_or(language.to_owned(), |c| format!("{language}-{c}"));
            out.insert("lang", format!("<w:lang w:val=\"{}\"/>", escaped(&tag)));
        }
        if let Some(raised) = is("text-position").and_then(|p| p.split_whitespace().next()) {
            let by = raised.trim_end_matches('%').parse().unwrap_or(0.0);
            let kind = match raised {
                "super" => "superscript",
                "sub" => "subscript",
                _ if by > 0.0 => "superscript",
                _ if by < 0.0 => "subscript",
                _ => "baseline",
            };
            out.insert("vertAlign", format!("<w:vertAlign w:val=\"{kind}\"/>"));
        }
        out
    }

    /// How the paragraphs of `style` lie, by what it says itself.
    pub(super) fn paragraph(&self, style: StyleNode<'a>) -> Look {
        let mut out = Look::new();
        let Some(said) = part(style, "paragraph") else {
            return out;
        };
        let is = |name: &str| attr(said, name);
        let length = |name: &str| in_twips(is(name));
        if let Some(side) = is("text-align") {
            let side = match side {
                "center" => "center",
                "end" => "end",
                "right" => "right",
                "justify" => "both",
                _ => "left",
            };
            out.insert("jc", format!("<w:jc w:val=\"{side}\"/>"));
        }
        let from_right = is("writing-mode").filter(|m| *m != "page");
        if let Some(mode) = from_right {
            let on = u8::from(mode.starts_with("rl"));
            out.insert("bidi", format!("<w:bidi w:val=\"{on}\"/>"));
        }
        let mut indent = String::new();
        for (name, side) in [("margin-left", "left"), ("margin-right", "right")] {
            if let Some(by) = length(name) {
                indent += &format!(" w:{side}=\"{by}\"");
            }
        }
        match length("text-indent") {
            Some(by) if by < 0 => indent += &format!(" w:hanging=\"{}\"", -by),
            Some(by) => indent += &format!(" w:firstLine=\"{by}\""),
            None => {}
        }
        if !indent.is_empty() {
            out.insert("ind", format!("<w:ind{indent}/>"));
        }
        let mut apart = String::new();
        for (name, side) in [("margin-top", "before"), ("margin-bottom", "after")] {
            if let Some(by) = length(name) {
                apart += &format!(" w:{side}=\"{}\"", by.max(0));
            }
        }
        let share = is("line-height").and_then(|h| h.strip_suffix('%')?.parse::<f64>().ok());
        if let Some(share) = share.filter(|s| (10.0..1000.0).contains(s)) {
            let lines = (share * 2.4).round();
            apart += &format!(" w:line=\"{lines}\" w:lineRule=\"auto\"");
        } else if is("line-height") == Some("normal") {
            apart += " w:line=\"240\" w:lineRule=\"auto\"";
        } else if let Some(by) = length("line-height") {
            apart += &format!(" w:line=\"{by}\" w:lineRule=\"exact\"");
        } else if let Some(by) = length("line-height-at-least") {
            apart += &format!(" w:line=\"{by}\" w:lineRule=\"atLeast\"");
        }
        if !apart.is_empty() {
            out.insert("spacing", format!("<w:spacing{apart}/>"));
        }
        if let Some(near) = is("contextual-spacing") {
            let on = u8::from(near == "true");
            out.insert(
                "contextualSpacing",
                format!("<w:contextualSpacing w:val=\"{on}\"/>"),
            );
        }
        if let Some(keep) = is("keep-with-next") {
            let on = u8::from(keep == "always");
            out.insert("keepNext", format!("<w:keepNext w:val=\"{on}\"/>"));
        }
        if let Some(starts) = is("break-before") {
            let on = u8::from(starts == "page");
            out.insert(
                "pageBreakBefore",
                format!("<w:pageBreakBefore w:val=\"{on}\"/>"),
            );
        }
        if let Some(colour) = digits(is("background-color")) {
            let shade = format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{colour}\"/>");
            out.insert("shd", shade);
        }
        let sides = lines(Some(said));
        if sides.contains("w:sz") {
            out.insert("pBdr", format!("<w:pBdr>{sides}</w:pBdr>"));
        }
        let hyphens = part(style, "text").and_then(|p| attr(p, "hyphenate"));
        if let Some(on) = hyphens {
            let whole = u8::from(on != "true");
            let kept = format!("<w:suppressAutoHyphens w:val=\"{whole}\"/>");
            out.insert("suppressAutoHyphens", kept);
        }
        out.extend(tabs(said, self.tabs_from_words).map(|tabs| ("tabs", tabs)));
        out
    }
}

/// The places that tabs go to. OpenDocument mostly counts them from where the
/// words start, and Word from the margin.
fn tabs(said: StyleNode, from_words: bool) -> Option<String> {
    let stops = child(said, "tab-stops")?;
    let from = in_twips(attr(said, "margin-left")).filter(|_| from_words);
    let from = from.unwrap_or(0);
    let each = elements(stops).filter_map(|stop| {
        let at = in_twips(attr(stop, "position"))? + from;
        let kind = match attr(stop, "type") {
            Some("right") => "right",
            Some("center") => "center",
            Some("char") => "decimal",
            _ => "left",
        };
        let dots = attr(stop, "leader-text").is_some_and(|t| matches!(t, "." | "·" | "…"))
            || attr(stop, "leader-style") == Some("dotted");
        let filled = match (dots, attr(stop, "leader-text")) {
            (true, _) => "dot",
            (_, Some("_")) => "underscore",
            _ if attr(stop, "leader-style") == Some("solid") => "underscore",
            _ => "none",
        };
        Some(format!(
            "<w:tab w:val=\"{kind}\" w:leader=\"{filled}\" w:pos=\"{at}\"/>"
        ))
    });
    let each: String = each.collect();
    (!each.is_empty()).then(|| format!("<w:tabs>{each}</w:tabs>"))
}

/// The first of the fonts in a list such as `'Liberation Serif', serif`.
pub(super) fn first_font(list: &str) -> String {
    let first = list.split(',').next().unwrap_or(list);
    first.trim().trim_matches(['\'', '"']).to_owned()
}

/// Word's name for a style that LibreOffice has under another.
pub(super) fn words_name(shown: &str) -> String {
    let same = match shown {
        "Standard" | "Default Paragraph Style" => "Normal",
        "Text body" => "Body Text",
        "Quotations" => "Quote",
        "Preformatted Text" => "HTML Preformatted",
        "Source Text" => "HTML Code",
        "Illustration" | "Figure" | "Table" | "Drawing" => "caption",
        "Footnote" => "footnote text",
        "Endnote" => "endnote text",
        "Internet link" | "Internet Link" => "Hyperlink",
        "Strong Emphasis" => "Strong",
        _ => {
            let numbered = |from: &str| shown.strip_prefix(from).filter(|n| n.len() == 1);
            return match (numbered("Heading "), numbered("Contents ")) {
                (Some(n), _) => format!("heading {n}"),
                (_, Some(n)) => format!("toc {n}"),
                _ => shown.to_owned(),
            };
        }
    };
    same.to_owned()
}

/// The name that people see of `style`.
pub(super) fn shown(style: StyleNode) -> String {
    let name = attr(style, "name").unwrap_or_default();
    match attr(style, "display-name") {
        Some(shown) => shown.to_owned(),
        None => name.replace("_20_", " "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_lines_are_words_own() {
        assert_eq!(in_twips(Some("2.54cm")), Some(1440));
        assert_eq!(in_twips(Some("50%")), None);
        assert_eq!(points("1e999cm"), None);
        assert_eq!(
            line("top", "0.5pt solid #1f3864"),
            "<w:top w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"1f3864\"/>"
        );
        assert_eq!(first_font("'Liberation Serif', serif"), "Liberation Serif");
        assert_eq!(words_name("Heading 2"), "heading 2");
        assert_eq!(words_name("Key message"), "Key message");
    }
}
