// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the styles of a web page say of the look of its words. Only the
//! plainest rules count, those for an element, a class or a name alone, as
//! these are what programs write that save a document as a page.

use std::collections::HashMap;

use super::dom::{Dom, Id};
use crate::model::Align;

/// A page can have more rules than this, and what they are for is no words.
const MOST_RULES: usize = 20_000;

/// What is said of the look of an element. Nothing is said of the rest.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Look {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub struck: Option<bool>,
    pub small_capitals: Option<bool>,
    /// Above the line, or below it.
    pub raised: Option<bool>,
    pub align: Option<Align>,
    pub behind: Option<[u8; 3]>,
    pub hidden: Option<bool>,
    /// It starts a new page when printed, or what follows it does.
    pub page_before: Option<bool>,
    pub page_after: Option<bool>,
}

impl Look {
    /// Adds what `css`, such as `font-weight: bold; color: red`, says.
    fn read(&mut self, css: &str) {
        for said in css.split(';') {
            let Some((name, value)) = said.split_once(':') else {
                continue;
            };
            let value = value.replace("!important", "").trim().to_ascii_lowercase();
            match name.trim().to_ascii_lowercase().as_str() {
                "font-weight" => {
                    let heavy = value.parse::<f64>().map(|w| w >= 600.0);
                    self.bold = Some(heavy.unwrap_or(value.starts_with("bold")));
                }
                "font-style" => {
                    self.italic = Some(value == "italic" || value.starts_with("oblique"));
                }
                "text-decoration" | "text-decoration-line" => {
                    self.underlined = Some(value.contains("underline"));
                    self.struck = Some(value.contains("line-through"));
                }
                "font-variant" | "font-variant-caps" => {
                    self.small_capitals = Some(value.contains("small-caps"));
                }
                "vertical-align" => {
                    self.raised = match value.as_str() {
                        "super" => Some(true),
                        "sub" => Some(false),
                        _ => None,
                    }
                }
                "text-align" => self.align = Some(side(&value)),
                "background" | "background-color" => self.behind = colour(&value),
                "page-break-before" | "break-before" => {
                    self.page_before = Some(new_page(&value));
                }
                "page-break-after" | "break-after" => {
                    self.page_after = Some(new_page(&value));
                }
                "display" => self.hidden = Some(value == "none"),
                _ => {}
            }
        }
    }

    /// This, where `over` says nothing else.
    fn under(self, over: Self) -> Self {
        Self {
            bold: over.bold.or(self.bold),
            italic: over.italic.or(self.italic),
            underlined: over.underlined.or(self.underlined),
            struck: over.struck.or(self.struck),
            small_capitals: over.small_capitals.or(self.small_capitals),
            raised: over.raised.or(self.raised),
            align: over.align.or(self.align),
            behind: over.behind.or(self.behind),
            hidden: over.hidden.or(self.hidden),
            page_before: over.page_before.or(self.page_before),
            page_after: over.page_after.or(self.page_after),
        }
    }
}

fn new_page(value: &str) -> bool {
    matches!(value, "always" | "page" | "left" | "right")
}

pub fn side(value: &str) -> Align {
    match value.trim().to_ascii_lowercase().as_str() {
        "center" | "middle" | "-webkit-center" => Align::Centre,
        "right" | "end" => Align::Right,
        _ => Align::Auto,
    }
}

/// A colour as `#fc0`, `#ffcc00` or `rgb(255, 204, 0)`. White is none, as
/// that is what paper is.
pub fn colour(value: &str) -> Option<[u8; 3]> {
    let value = value.trim();
    let made = if let Some(hex) = value.strip_prefix('#') {
        let hex: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
        let two = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
        let one = |at: usize| {
            u8::from_str_radix(hex.get(at..=at)?, 16)
                .ok()
                .map(|d| d * 17)
        };
        match hex.len() {
            3 => [one(0)?, one(1)?, one(2)?],
            6 => [two(0)?, two(2)?, two(4)?],
            _ => return None,
        }
    } else {
        let inside = value.strip_prefix("rgb")?.split_once('(')?.1;
        let inside = inside.split_once(')')?.0;
        let apart = |c: char| c == ',' || c == '/' || c.is_whitespace();
        let mut parts = inside.split(apart).filter(|p| !p.is_empty());
        let mut next = || parts.next()?.parse::<u8>().ok();
        let rgb = [next()?, next()?, next()?];
        // One that lets all of what is behind it through.
        if parts.next().and_then(|a| a.parse::<f64>().ok()) == Some(0.0) {
            return None;
        }
        rgb
    };
    (made != [255; 3]).then_some(made)
}

/// The rules of a page, by the element, the class or the name that they are
/// for.
#[derive(Default)]
pub struct Rules(HashMap<String, Look>);

impl Rules {
    pub fn read(dom: &Dom) -> Self {
        let mut rules = Self::default();
        for sheet in dom.all().filter(|n| dom.is(*n, "style")) {
            let css: String = (dom.kids(sheet).iter())
                .filter_map(|k| dom.text(*k))
                .collect();
            rules.add(&css);
        }
        rules
    }

    fn add(&mut self, css: &str) {
        let css = without_comments(css);
        let mut rest = css.as_str();
        while let Some(open) = rest.find('{') {
            let names = rest[..open].trim();
            let names = names.rsplit([';', '}']).next().unwrap_or(names).trim();
            let inside = &rest[open + 1..];
            if names.starts_with('@') {
                // Rules for print, or for a narrow window, and letters.
                rest = after_block(inside);
                continue;
            }
            let Some(close) = inside.find('}') else {
                return;
            };
            let mut look = Look::default();
            look.read(&inside[..close]);
            rest = &inside[close + 1..];
            if look == Look::default() || self.0.len() > MOST_RULES {
                continue;
            }
            for name in names.split(',') {
                let name = name.trim();
                let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '#');
                if name.chars().all(plain) && !name.is_empty() {
                    let was = self.0.entry(name.to_string()).or_default();
                    *was = was.under(look);
                }
            }
        }
    }

    /// The look of an element, by the rules and by what it says itself.
    pub fn of(&self, dom: &Dom, id: Id) -> Look {
        let mut look = Look::default();
        let name = dom.name(id);
        if !self.0.is_empty() {
            let mut add = |key: &str| {
                if let Some(said) = self.0.get(key) {
                    look = look.under(*said);
                }
            };
            add(name);
            for class in dom.classes(id) {
                add(&format!(".{class}"));
                add(&format!("{name}.{class}"));
            }
            if let Some(own) = dom.attr(id, "id") {
                add(&format!("#{own}"));
            }
        }
        if let Some(own) = dom.attr(id, "align") {
            look.align = Some(side(own));
        }
        if let Some(own) = dom.attr(id, "bgcolor") {
            look.behind = colour(own);
        }
        if let Some(own) = dom.attr(id, "style") {
            look.read(own);
        }
        look
    }
}

/// The width that an element says itself that it has.
pub fn width(dom: &Dom, id: Id) -> Option<&str> {
    let mut said = dom.attr(id, "style")?.split(';');
    said.find_map(|s| {
        let (name, value) = s.split_once(':')?;
        (name.trim() == "width").then(|| value.trim())
    })
}

fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some((before, after)) = rest.split_once("/*") {
        out.push_str(before);
        rest = after.split_once("*/").map_or("", |(_, rest)| rest);
    }
    out + rest
}

/// What follows a block in braces, past the start of which `text` is.
fn after_block(text: &str) -> &str {
    let mut deep = 1;
    for (at, b) in text.bytes().enumerate() {
        match b {
            b'{' => deep += 1,
            b'}' => deep -= 1,
            _ => {}
        }
        if deep == 0 {
            return &text[at + 1..];
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_and_what_an_element_says_itself() {
        let dom = Dom::read(
            "<style>@import url(x.css); /* {a} */ .c1, p.c2 { font-weight: 700 } @media print { .c1 { display: none } } .a .b { font-style: italic } #x { text-align: center }</style><p class=c1 style='font-style:italic; font-weight: 400'>a<p class=c2 id=x>b<span class=b>c",
        );
        let rules = Rules::read(&dom);
        let of = |text: &str| {
            let words = dom.all().find(|n| dom.text(*n) == Some(text)).unwrap();
            rules.of(&dom, dom.parent(words).unwrap())
        };
        let one = of("a");
        assert_eq!(
            (one.bold, one.italic, one.hidden),
            (Some(false), Some(true), None)
        );
        let two = of("b");
        assert_eq!((two.bold, two.align), (Some(true), Some(Align::Centre)));
        assert_eq!(of("c"), Look::default());
    }

    #[test]
    fn colours() {
        let all = ["#fc0", "#FFCC00", "rgb(255, 204, 0)", "rgba(255 204 0 / 1)"];
        assert!(all.iter().all(|c| colour(c) == Some([255, 204, 0])));
        let none = [
            "#fff",
            "transparent",
            "rgba(1,1,1,0)",
            "#é1",
            "rgb(300,0,0)",
        ];
        assert!(none.iter().all(|c| colour(c).is_none()));
    }
}
