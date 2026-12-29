// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Word document's styles and lists say: what each paragraph is,
//! and how much of its look to keep.

use std::collections::HashMap;

use quoin_source::{Language, PLAIN, StyleLook, StyleSide};
use roxmltree::{Document, Node};

use super::lines::{Style as TableStyle, TableStyles};
use super::runs::symbol;
use super::tabs::{Stop, stops};
use crate::headings::{Pattern, Shown};
use crate::letters;
use crate::model::{Align, Form, Mark};
use crate::xml::{attr, child, elements, is_on};

/// How text looks, as far as an import keeps it. `None` says nothing, so
/// what is underneath shows through.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Look {
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
    pub(super) strike: Option<bool>,
    pub(super) small_caps: Option<bool>,
    pub(super) hidden: Option<bool>,
    pub(super) raised: Option<Mark>,
    pub(super) highlight: Option<bool>,
    pub(super) colour: Option<String>,
    /// A font whose letters are all one width.
    pub(super) mono: Option<bool>,
    pub(super) size: Option<f64>,
    /// In hundredths of that of the words round it, where it stands out.
    pub(super) share: Option<u16>,
    /// Where it is not the document's.
    pub(super) language: Option<Language>,
    // Of paragraphs.
    pub(super) fill: Option<String>,
    pub(super) bar: Option<String>,
    /// Whether it has a line over it and under it, and none at its sides.
    pub(super) lines: Option<(bool, bool)>,
    pub(super) indent: Option<f64>,
    /// How far in from the other side it ends.
    pub(super) ends: Option<f64>,
    /// How much further in the first line starts, in centimetres.
    pub(super) first: Option<f64>,
    /// How much further in the others are.
    pub(super) hang: Option<f64>,
    /// How many times as far apart as usual its lines are.
    pub(super) apart: Option<f64>,
    /// How much space is over it and under it, in centimetres, and whether
    /// there is none between it and another in the same style.
    pub(super) before: Option<f64>,
    pub(super) after: Option<f64>,
    pub(super) contextual: Option<bool>,
    pub(super) align: Option<Align>,
    /// It runs from the right.
    pub(super) from_right: Option<bool>,
    /// The paragraph starts a page.
    pub(super) starts_page: Option<bool>,
}

pub(super) const MONO: &str = "consolas|courier|courier new|menlo|monaco|lucida console|source code pro|\
    cascadia code|cascadia mono|liberation mono|dejavu sans mono|roboto mono|\
    ubuntu mono|jetbrains mono|fira code|andale mono|sf mono";

impl Look {
    pub(super) fn read(run: Option<Node>, paragraph: Option<Node>) -> Self {
        let mut out = Self::default();
        for n in run.into_iter().flat_map(elements) {
            let on = Some(is_on(n));
            match n.tag_name().name() {
                "b" => out.bold = on,
                "i" => out.italic = on,
                "u" => out.underline = on,
                "strike" | "dstrike" => out.strike = on,
                "smallCaps" => out.small_caps = on,
                "vanish" => out.hidden = on,
                "vertAlign" => {
                    out.raised = match attr(n, "val") {
                        Some("superscript") => Some(Mark::Superscript),
                        Some("subscript") => Some(Mark::Subscript),
                        _ => None,
                    }
                }
                "highlight" => out.highlight = on,
                "color" => out.colour = attr(n, "val").and_then(colour),
                "sz" => out.size = half_points(n),
                "rFonts" => {
                    out.mono = attr(n, "ascii")
                        .map(|f| MONO.split('|').any(|m| f.eq_ignore_ascii_case(m)));
                }
                _ => {}
            }
        }
        for n in paragraph.into_iter().flat_map(elements) {
            match n.tag_name().name() {
                "shd" => {
                    out.fill = attr(n, "fill")
                        .and_then(any_colour)
                        .filter(|c| c != "ffffff")
                }
                "pBdr" => {
                    let has = |side: &str| {
                        child(n, side).is_some_and(|b| is_on(b) && attr(b, "val") != Some("nil"))
                    };
                    let open = !has("left") && !has("right");
                    out.lines = Some((open && has("top"), open && has("bottom")));
                    out.bar = child(n, "left")
                        .filter(|b| is_on(*b) && attr(*b, "val") != Some("nil"))
                        .map(|b| {
                            attr(b, "color")
                                .and_then(any_colour)
                                .unwrap_or_else(|| "000000".into())
                        });
                }
                "spacing" => {
                    let line = attr(n, "line").and_then(|l| l.parse::<f64>().ok());
                    let share = !matches!(attr(n, "lineRule"), Some("exact" | "atLeast"));
                    out.apart = line.filter(|_| share).map(|l| l / 240.0);
                    out.before = twips(n, "before");
                    out.after = twips(n, "after");
                }
                "ind" => {
                    out.indent = twips(n, "left").or_else(|| twips(n, "start"));
                    out.ends = twips(n, "right").or_else(|| twips(n, "end"));
                    out.hang = twips(n, "hanging");
                    out.first = out.hang.map(|_| 0.0).or_else(|| twips(n, "firstLine"));
                    if out.hang.is_none() && out.first.is_some() {
                        out.hang = Some(0.0);
                    }
                }
                "contextualSpacing" => out.contextual = Some(is_on(n)),
                "jc" => {
                    out.align = match attr(n, "val") {
                        Some("center") => Some(Align::Centre),
                        Some("right" | "end") => Some(Align::Right),
                        _ => Some(Align::Left),
                    }
                }
                "bidi" => out.from_right = Some(is_on(n)),
                "pageBreakBefore" => out.starts_page = Some(is_on(n)),
                _ => {}
            }
        }
        out
    }

    /// This over `under`.
    pub(super) fn over(self, under: Self) -> Self {
        Self {
            bold: self.bold.or(under.bold),
            italic: self.italic.or(under.italic),
            underline: self.underline.or(under.underline),
            strike: self.strike.or(under.strike),
            small_caps: self.small_caps.or(under.small_caps),
            hidden: self.hidden.or(under.hidden),
            raised: self.raised.or(under.raised),
            highlight: self.highlight.or(under.highlight),
            colour: self.colour.or(under.colour),
            lines: self.lines.or(under.lines),
            mono: self.mono.or(under.mono),
            size: self.size.or(under.size),
            share: self.share.or(under.share),
            language: self.language.or(under.language),
            fill: self.fill.or(under.fill),
            bar: self.bar.or(under.bar),
            indent: self.indent.or(under.indent),
            ends: self.ends.or(under.ends),
            first: self.first.or(under.first),
            hang: self.hang.or(under.hang),
            apart: self.apart.or(under.apart),
            before: self.before.or(under.before),
            after: self.after.or(under.after),
            contextual: self.contextual.or(under.contextual),
            align: self.align.or(under.align),
            from_right: self.from_right.or(under.from_right),
            starts_page: self.starts_page.or(under.starts_page),
        }
    }

    /// How much further in the lines after the first are, where that shows.
    pub(super) fn hangs(&self) -> Option<f64> {
        self.hang.filter(|h| (0.2..=10.0).contains(h))
    }

    /// This as one of the document's own styles, or `None` when it looks
    /// like ordinary text.
    pub(super) fn own(&self, character: bool, text_size: Option<f64>) -> Option<StyleLook> {
        let hex = |c: &Option<String>| c.as_ref().map(|c| format!("#{c}"));
        let mut out = StyleLook {
            size: self.size.filter(|s| Some(*s) != text_size),
            bold: self.bold == Some(true),
            italic: self.italic == Some(true),
            underline: self.underline == Some(true),
            strike: self.strike == Some(true),
            small_caps: self.small_caps == Some(true),
            colour: hex(&self.colour),
            ..StyleLook::default()
        };
        if character {
            out.highlight = self.highlight == Some(true);
        } else {
            out.align = match self.align {
                Some(Align::Centre) => Some(StyleSide::Center),
                Some(Align::Right) => Some(StyleSide::Right),
                _ => None,
            };
            out.fill = hex(&self.fill);
            out.bar = hex(&self.bar);
            out.hang = self.hangs();
            // Word measures to the lines after the first.
            let left = self.indent.map(|i| i - out.hang.unwrap_or(0.0));
            out.indent = left.filter(|i| *i > 0.1);
        }
        (out != StyleLook::default()).then_some(out)
    }
}

/// Six hexadecimal digits in lower case.
pub(super) fn any_colour(value: &str) -> Option<String> {
    (value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}

/// A colour someone chose. Black and the greys near it are how documents
/// set plain text.
pub(super) fn colour(value: &str) -> Option<String> {
    let c = any_colour(value)?;
    let part = |i: usize| i32::from_str_radix(&c[i..i + 2], 16).unwrap_or(0);
    let (r, g, b) = (part(0), part(2), part(4));
    let grey = (r - g).abs() < 12 && (g - b).abs() < 12;
    (!grey).then_some(c)
}

/// A length in twentieths of a point, as centimetres.
pub(super) fn twips(node: Node, name: &str) -> Option<f64> {
    let value = attr(node, name)?;
    // The strict dialect may write a unit.
    if let Ok(t) = value.parse::<f64>() {
        return Some(t / 1440.0 * 2.54);
    }
    let (n, unit) = value.split_at(value.len().checked_sub(2)?);
    let n: f64 = n.parse().ok()?;
    Some(match unit {
        "pt" => n / 72.0 * 2.54,
        "cm" => n,
        "mm" => n / 10.0,
        "in" => n * 2.54,
        _ => return None,
    })
}

pub(super) fn half_points(node: Node) -> Option<f64> {
    let value = attr(node, "val")?;
    let size = match value.strip_suffix("pt") {
        Some(points) => points.parse().ok()?,
        None => value.parse::<f64>().ok()? / 2.0,
    };
    (1.0..=200.0).contains(&size).then_some(size)
}

#[derive(Debug, Default)]
pub(super) struct Style {
    /// In lower case, as Word's own names vary in it.
    pub(super) name: String,
    /// As the person sees it.
    pub(super) shown: String,
    pub(super) based_on: Option<String>,
    /// The style Return goes on with after it.
    pub(super) next: Option<String>,
    pub(super) custom: bool,
    pub(super) look: Look,
    pub(super) list: Option<(String, usize)>,
    pub(super) level: Option<u8>,
    /// Where its tabs stop.
    pub(super) stops: Vec<Stop>,
}

#[derive(Debug, Default)]
pub(super) struct Styles {
    pub(super) by_id: HashMap<String, Style>,
    pub(super) tables: TableStyles,
    /// The style of a paragraph that names none.
    pub(super) normal: Option<String>,
    pub(super) defaults: Look,
    pub(super) default_justified: bool,
    /// As in [`Look`], where no style says.
    pub(super) apart: Option<f64>,
    pub(super) after: Option<f64>,
    /// Words stay whole at the end of a line, in a file that has the others
    /// broken. LibreOffice says both of every file.
    pub(super) whole_words: bool,
    /// Paragraphs run from the right unless they say otherwise.
    pub(super) from_right: bool,
    /// What Word checks the spelling in: ordinary text, text that runs from
    /// the right, and that of East Asia. It says all three of any document.
    spelling: [Option<String>; 3],
}

/// What a paragraph is, by its style.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Role {
    Body,
    Title,
    Subtitle,
    Heading(u8),
    /// A line of a table of contents.
    Contents,
    /// A line of the index.
    Index,
    Caption,
    Quote,
    Code,
    /// A style the document made for itself.
    Own(String),
}

/// The style of a paragraph that names none, among the `styles` of a file.
/// LibreOffice doesn't say which that is, and calls it by Word's name.
pub(super) fn usual_style<'a, 'b>(styles: Node<'a, 'b>) -> Option<Node<'a, 'b>> {
    let of_paragraphs = || {
        elements(styles)
            .filter(|n| n.tag_name().name() == "style" && attr(*n, "type") == Some("paragraph"))
    };
    let says = |n: &Node| matches!(attr(*n, "default"), Some("1" | "true" | "on"));
    let named = |n: &Node| {
        let name = child(*n, "name").and_then(|n| attr(n, "val"));
        name.is_some_and(|n| n.eq_ignore_ascii_case("normal"))
    };
    of_paragraphs()
        .find(says)
        .or_else(|| of_paragraphs().find(named))
}

/// Whether words stay whole at the ends of lines, where `paragraph` says.
fn keeps_words(paragraph: Option<Node>) -> Option<bool> {
    child(paragraph?, "suppressAutoHyphens").map(|n| is_on(n))
}

impl Styles {
    pub(super) fn read(text: &str) -> Self {
        let Ok(tree) = Document::parse(text) else {
            return Self::default();
        };
        let mut out = Self::default();
        if let Some(defaults) = child(tree.root_element(), "docDefaults") {
            let run = child(defaults, "rPrDefault").and_then(|n| child(n, "rPr"));
            let paragraph = child(defaults, "pPrDefault").and_then(|n| child(n, "pPr"));
            out.defaults = Look::read(run, None);
            let look = Look::read(None, paragraph);
            out.apart = look.apart;
            // Word writes that there are none as a list with nothing in it.
            out.after = look.after.or(child(defaults, "pPrDefault").map(|_| 0.0));
            out.default_justified = is_justified(paragraph);
            out.from_right = paragraph.is_some_and(is_from_right);
            out.whole_words = keeps_words(paragraph).unwrap_or(false);
            out.spells(run);
        }
        let usual = usual_style(tree.root_element()).and_then(|s| attr(s, "styleId"));
        for s in elements(tree.root_element()).filter(|n| n.tag_name().name() == "style") {
            let Some(id) = attr(s, "styleId") else {
                continue;
            };
            if attr(s, "type") == Some("table") {
                out.tables.insert(id.to_string(), TableStyle::read(s));
            }
            let paragraph = child(s, "pPr");
            if attr(s, "type") == Some("paragraph") && usual == Some(id) {
                out.normal = Some(id.to_string());
                out.default_justified |= is_justified(paragraph);
                out.from_right |= paragraph.is_some_and(is_from_right);
                out.whole_words = keeps_words(paragraph).unwrap_or(out.whole_words);
                out.spells(child(s, "rPr"));
            }
            let shown = child(s, "name")
                .and_then(|n| attr(n, "val"))
                .unwrap_or(id)
                .to_string();
            out.by_id.insert(
                id.to_string(),
                Style {
                    name: shown.to_lowercase(),
                    custom: matches!(attr(s, "customStyle"), Some("1" | "true" | "on"))
                        || !words_own(&shown.to_lowercase()),
                    shown,
                    based_on: child(s, "basedOn")
                        .and_then(|n| attr(n, "val"))
                        .map(str::to_string),
                    next: (child(s, "next").and_then(|n| attr(n, "val"))).map(str::to_string),
                    look: Look::read(child(s, "rPr"), paragraph),
                    list: paragraph.and_then(list_of),
                    level: paragraph.and_then(outline_level),
                    stops: stops(paragraph),
                },
            );
        }
        out
    }

    fn spells(&mut self, run: Option<Node>) {
        let Some(said) = run.and_then(|r| child(r, "lang")) else {
            return;
        };
        for (tag, name) in self.spelling.iter_mut().zip(["val", "bidi", "eastAsia"]) {
            *tag = attr(said, name).map(str::to_string).or(tag.take());
        }
    }

    /// The language of a document with these words in it.
    pub(super) fn language(&self, words: &str) -> Option<String> {
        letters::language(words, &self.spelling.each_ref().map(|s| s.as_deref()))
    }

    /// The style and those it is based on, nearest first.
    pub(super) fn chain(&self, id: &str) -> Vec<&Style> {
        let mut out = Vec::new();
        let mut next = self.by_id.get(id);
        while let Some(s) = next {
            out.push(s);
            // A style based on itself, by way of others, goes on for ever.
            next = if out.len() < 20 {
                s.based_on.as_ref().and_then(|b| self.by_id.get(b))
            } else {
                None
            };
        }
        out
    }

    /// How a style looks, without what it takes from plain text.
    pub(super) fn look(&self, id: &str) -> Look {
        self.chain(id)
            .into_iter()
            .filter(|s| s.name != "normal" && s.name != "default paragraph font")
            .fold(Look::default(), |look, s| look.over(s.look.clone()))
    }

    pub(super) fn role(&self, id: &str) -> Role {
        for (i, s) in self.chain(id).into_iter().enumerate() {
            if let Some(n) = s.name.strip_prefix("heading ")
                && let Ok(level @ 1..=9) = n.trim().parse::<u8>()
            {
                return Role::Heading(level.min(6));
            }
            if s.name.starts_with("toc ") || s.name == "table of figures" {
                return Role::Contents;
            }
            if s.name
                .strip_prefix("index ")
                .is_some_and(|n| n.trim().parse::<u8>().is_ok())
            {
                return Role::Index;
            }
            match s.name.as_str() {
                "title" => return Role::Title,
                "subtitle" => return Role::Subtitle,
                "caption" => return Role::Caption,
                "quote" | "intense quote" | "block text" | "quotations" => return Role::Quote,
                "html preformatted" | "macro text" | "plain text" | "source code" | "code"
                | "code block" | "preformatted text" => return Role::Code,
                _ => {}
            }
            if let Some(level) = s.level {
                return Role::Heading(level);
            }
            if i == 0 && !s.custom {
                // One of Word's own that sets ordinary text.
                return match s.based_on.as_deref() {
                    Some(b) if Some(b) != self.normal.as_deref() => continue,
                    _ => Role::Body,
                };
            }
        }
        match self.by_id.get(id) {
            Some(s) if s.custom => Role::Own(id.to_string()),
            _ => Role::Body,
        }
    }

    /// What comes after a paragraph in the style `id`, where that is not the
    /// same again: ordinary text, or one of the document's own styles, which
    /// `named` knows by their ids.
    pub(super) fn after(&self, id: &str, named: impl Fn(&str) -> Option<String>) -> Option<String> {
        let next = self.by_id.get(id)?.next.as_deref()?;
        if next == id {
            return None;
        }
        named(next).or_else(|| {
            let plain = self.by_id.contains_key(next) && self.role(next) == Role::Body;
            plain.then(|| PLAIN.to_string())
        })
    }

    pub(super) fn text_size(&self) -> Option<f64> {
        self.normal
            .as_ref()
            .and_then(|n| self.by_id.get(n))
            .and_then(|s| s.look.size)
            .or(self.defaults.size)
    }

    /// The colour of the first level, which most documents give them all.
    pub(super) fn heading_colour(&self) -> Option<String> {
        let first = self.by_id.iter().find(|(_, s)| s.name == "heading 1")?;
        self.look(first.0).colour
    }

    /// Whether the paragraphs of a style each start a page.
    pub(super) fn starts_page(&self, style: Option<&str>) -> bool {
        style.is_some_and(|id| self.look(id).starts_page == Some(true))
    }

    pub(super) fn justified(&self) -> bool {
        self.default_justified
    }
}

fn is_from_right(paragraph: Node) -> bool {
    child(paragraph, "bidi").is_some_and(is_on)
}

pub(super) fn is_justified(paragraph: Option<Node>) -> bool {
    paragraph
        .and_then(|p| child(p, "jc"))
        .and_then(|j| attr(j, "val"))
        == Some("both")
}

/// Whether a style is one every Word document has. Other writers do not
/// always say which styles a document made for itself.
pub(super) fn words_own(name: &str) -> bool {
    const NAMES: &str = "normal|body text|text body|no spacing|header|footer|header and footer|footnote text|\
        endnote text|footnote|endnote|footnote reference|endnote reference|\
        footnote characters|endnote characters|footnote anchor|endnote anchor|\
        table of figures|table contents|table heading|frame contents|toc heading|macro text|\
        message header|salutation|signature|closing|date|note heading|envelope address|\
        envelope return|document map|balloon text|annotation text|annotation reference|\
        annotation subject|comment text|comment reference|comment subject|\
        default paragraph font|strong|emphasis|hyperlink|followedhyperlink|internet link|\
        visited internet link|page number|line number|placeholder text|subtle emphasis|\
        intense emphasis|subtle reference|intense reference|book title|bibliography|\
        revision|mention|unresolved mention|smart link|bullets|bullet symbols|\
        numbering symbols|table grid|table normal|no list|title|subtitle|caption|figure|\
        table|quote|intense quote|block text|plain text|quotations|preformatted text";
    const STARTS: &[&str] = &[
        "body text ",
        "text body ",
        "list",
        "index",
        "toc ",
        "heading ",
        "html ",
        "normal ",
        "contents ",
        "e-mail ",
    ];
    NAMES.split('|').any(|n| n == name)
        || STARTS.iter().any(|s| name.starts_with(s))
        || name.ends_with(" char")
}

/// The numbering a paragraph or a style asks for: the list and the level.
pub(super) fn list_of(paragraph: Node) -> Option<(String, usize)> {
    let n = child(paragraph, "numPr")?;
    let level = child(n, "ilvl")
        .and_then(|l| attr(l, "val"))
        .and_then(|l| l.parse().ok())
        .unwrap_or(0);
    let id = child(n, "numId").and_then(|i| attr(i, "val"))?;
    Some((id.to_string(), level))
}

/// A heading level from 1, set apart from any heading style.
pub(super) fn outline_level(paragraph: Node) -> Option<u8> {
    let level: u8 = attr(child(paragraph, "outlineLvl")?, "val")?.parse().ok()?;
    // 9 is body text.
    (level < 9).then(|| (level + 1).min(6))
}

type Level = Option<(u64, Form)>;

#[derive(Debug, Default)]
pub(super) struct Numbering {
    /// Each list's levels: the first number and how the numbers show, or
    /// `None` for bullets.
    pub(super) lists: HashMap<String, Vec<Level>>,
    /// How far in each list's levels stand, in centimetres.
    pub(super) indents: HashMap<String, Vec<f64>>,
    /// The number at each level as Word has it, such as `%1.%2`, and
    /// Typst's sign for how that level counts.
    pub(super) texts: HashMap<String, Vec<(String, char)>>,
    /// The list that each one counts in, where several share it.
    kinds: HashMap<String, String>,
}

impl Numbering {
    /// The list that `id` counts in.
    pub(super) fn kind<'a>(&'a self, id: &'a str) -> &'a str {
        self.kinds.get(id).map_or(id, String::as_str)
    }

    /// Whether the numbers of the list `id` have a word before them.
    pub(super) fn is_named(&self, id: &str) -> bool {
        let text = self.texts.get(id).and_then(|t| t.first());
        text.is_some_and(|(text, _)| text.starts_with(char::is_alphabetic))
    }

    /// Whether the numbers at `level` of the list `id` are 1, 2, 3 after
    /// that of the level above, as in `%1.%2`.
    pub(super) fn is_under(&self, id: &str, level: usize) -> bool {
        let text = self.texts.get(id).and_then(|t| t.get(level));
        text.is_some_and(|(text, sign)| {
            let has = |n: usize| text.contains(&format!("%{n}"));
            *sign == '1' && level > 0 && has(level) && has(level + 1)
        })
    }

    /// The pattern of the numbers of headings that are in the list `id`, the
    /// first `levels` of it.
    pub(super) fn pattern(&self, id: &str, levels: usize) -> Option<Pattern> {
        let texts = self.texts.get(id)?;
        let shown = |(text, _): &(String, char)| {
            let mut each = text.split('%');
            let mut out = Shown {
                after: each.next()?.into(),
                ..Default::default()
            };
            for part in each {
                let digit = part.chars().next()?.to_digit(10)?;
                let level = (digit as usize).checked_sub(1)?;
                let before = std::mem::replace(&mut out.after, part[1..].into());
                out.parts.push((before, level, texts.get(level)?.1));
            }
            out.after.truncate(out.after.trim_end().len());
            Some(out)
        };
        let all: Option<Vec<Shown>> = texts.get(..levels)?.iter().map(shown).collect();
        Pattern::of(&all?)
    }

    /// Whether the bullets at `level` of the list `id` are boxes to tick, and
    /// ones that are ticked.
    pub(super) fn box_at(&self, id: &str, level: usize) -> Option<bool> {
        let (bullet, _) = self.texts.get(id)?.get(level)?;
        match bullet.as_str() {
            "☐" | "❑" | "❏" | "❐" | "❒" | "◻" | "▢" => Some(false),
            "☑" | "☒" => Some(true),
            _ => None,
        }
    }

    pub(super) fn read(text: &str) -> Self {
        let Ok(tree) = Document::parse(text) else {
            return Self::default();
        };
        let level = |n: Node| -> (usize, Level) {
            let at = attr(n, "ilvl").and_then(|l| l.parse().ok()).unwrap_or(0);
            let format = child(n, "numFmt").and_then(|f| attr(f, "val"));
            let start = child(n, "start")
                .and_then(|s| attr(s, "val"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(1);
            let numbered = !matches!(format, Some("bullet" | "none"));
            let kind = sign(format);
            // Such as `(%2)`, or `%1.%2.` with the numbers of the levels above.
            let text = child(n, "lvlText").and_then(|t| attr(t, "val"));
            let form = match text.and_then(|t| Some((t.split_once('%')?.0, t.rsplit_once('%')?.1)))
            {
                Some((before, after)) => Form::new(
                    kind,
                    before,
                    after.trim_start_matches(|c: char| c.is_ascii_digit()),
                ),
                None => Form::new(kind, "", "."),
            };
            (at, numbered.then_some((start, form)))
        };
        let set = |levels: &mut Vec<Level>, at: usize, value| {
            if at < 9 {
                if levels.len() <= at {
                    levels.resize(at + 1, Some((1, Form::default())));
                }
                levels[at] = value;
            }
        };
        // What stands in the number of a level, as "%1.%2".
        let text = |l: Node| -> (String, char) {
            let get = |name| child(l, name).and_then(|c| attr(c, "val"));
            let words = get("lvlText").unwrap_or_default();
            let mut signs = words.chars();
            if let (Some("bullet"), Some(c), None) = (get("numFmt"), signs.next(), signs.next()) {
                let fonts = child(l, "rPr").and_then(|r| child(r, "rFonts"));
                let font = fonts.and_then(|f| attr(f, "ascii"));
                let sign = symbol(font, Some(&format!("{:x}", u32::from(c))));
                return (sign.into(), '1');
            }
            (words.into(), sign(get("numFmt")))
        };
        let mut kinds: HashMap<&str, Vec<Level>> = HashMap::new();
        let mut kind_indents: HashMap<&str, Vec<f64>> = HashMap::new();
        let mut kind_texts: HashMap<&str, Vec<(String, char)>> = HashMap::new();
        let mut out = Self::default();
        for n in elements(tree.root_element()) {
            match n.tag_name().name() {
                "abstractNum" => {
                    let mut levels = Vec::new();
                    for l in elements(n).filter(|l| l.tag_name().name() == "lvl") {
                        let (at, value) = level(l);
                        set(&mut levels, at, value);
                    }
                    if let Some(id) = attr(n, "abstractNumId") {
                        let indents = elements(n)
                            .filter(|l| l.tag_name().name() == "lvl")
                            .map(|l| Look::read(None, child(l, "pPr")).indent.unwrap_or(0.0));
                        kind_indents.insert(id, indents.collect());
                        let texts = elements(n).filter(|l| l.tag_name().name() == "lvl");
                        kind_texts.insert(id, texts.map(text).collect());
                        kinds.insert(id, levels);
                    }
                }
                "num" => {
                    let kind = child(n, "abstractNumId").and_then(|a| attr(a, "val"));
                    let mut levels = kind.and_then(|a| kinds.get(a).cloned()).unwrap_or_default();
                    let mut texts = kind.and_then(|a| kind_texts.get(a).cloned());
                    for o in elements(n).filter(|o| o.tag_name().name() == "lvlOverride") {
                        let at = attr(o, "ilvl").and_then(|l| l.parse().ok()).unwrap_or(0);
                        if let Some(l) = child(o, "lvl") {
                            set(&mut levels, at, level(l).1);
                            if let Some(old) = texts.as_mut().and_then(|t| t.get_mut(at)) {
                                *old = text(l);
                            }
                        }
                        if let Some(start) = child(o, "startOverride")
                            .and_then(|s| attr(s, "val"))
                            .and_then(|s| s.parse().ok())
                            && !matches!(levels.get(at), Some(None))
                        {
                            let form = levels.get(at).cloned().flatten().unwrap_or_default().1;
                            set(&mut levels, at, Some((start, form)));
                        }
                    }
                    if let Some(id) = attr(n, "numId") {
                        if let Some(kind) = kind {
                            out.kinds.insert(id.to_string(), format!("list {kind}"));
                        }
                        if let Some(indents) = kind.and_then(|a| kind_indents.get(a)) {
                            out.indents.insert(id.to_string(), indents.clone());
                        }
                        if let Some(texts) = texts {
                            out.texts.insert(id.to_string(), texts);
                        }
                        out.lists.insert(id.to_string(), levels);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Typst's sign for how Word counts.
fn sign(format: Option<&str>) -> char {
    match format {
        Some("lowerLetter") => 'a',
        Some("upperLetter") => 'A',
        Some("lowerRoman") => 'i',
        Some("upperRoman") => 'I',
        _ => '1',
    }
}

/// A function's name from a style's: "Key message" is `key-message`.
pub(crate) fn style_name(shown: &str) -> String {
    let mut out = String::new();
    for c in shown.to_lowercase().chars() {
        if typst_syntax::is_id_continue(c) && c != '_' && c != '-' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if !typst_syntax::is_ident(&out) || typst_name(&out) {
        format!("style-{out}").trim_end_matches('-').to_string()
    } else {
        out
    }
}

/// Names and words Typst has uses for, which a style must not take over.
pub(super) fn typst_name(name: &str) -> bool {
    const NAMES: &str = "align alignment angle arguments array assert bibliography block body bool bottom \
        box bytes calc center circle cite cmyk colbreak color columns content context \
        counter csv curve datetime decimal dictionary direction document duration ellipse \
        emoji emph end enum eval figure float footnote fraction function gradient grid h \
        heading hide highlight horizon html image int json label layout left length line \
        linebreak link list locate lorem lower luma math measure metadata module move \
        numbering outline overline pad page pagebreak panic par parbreak path pdf place \
        plugin polygon query quote ratio raw read rect ref regex relative repeat repr rgb \
        right rotate scale selector skew smallcaps smartquote square stack start state std \
        str strike stroke strong style sub super sym symbol sys table target terms text \
        tiling title toml top type underline upper v version xml yaml and as auto break \
        context continue else false for if import in include let none not or return set \
        show true while";
    NAMES.split(' ').any(|n| n == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_that_changes_a_level_numbers_headings_its_own_way() {
        let read = Numbering::read(
            r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:lvl w:ilvl="0"><w:numFmt w:val="upperLetter"/><w:lvlText w:val="%1"/></w:lvl></w:lvlOverride></w:num></w:numbering>"#,
        );
        let shown = |id| read.pattern(id, 2).map(|p| p.typst());
        assert_eq!(shown("1").as_deref(), Some("I.1"));
        assert_eq!(shown("2").as_deref(), Some("A.1"));
    }
}
