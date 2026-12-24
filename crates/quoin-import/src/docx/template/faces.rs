// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a Word file's text looks: its theme, and what each style comes to
//! with those it is based on. An import keeps little of this, a template
//! nearly all.

use std::cell::RefCell;
use std::collections::HashMap;

use roxmltree::Node;

use crate::docx::styles::{any_colour, half_points, twips};
use crate::typst::string;
use crate::xml::{attr, child, elements, is_on};

/// A theme's fonts and colours.
#[derive(Debug, Default)]
pub(super) struct Theme {
    major: Option<String>,
    minor: Option<String>,
    colours: HashMap<String, String>,
}

impl Theme {
    pub(super) fn read(root: Node) -> Self {
        let find = |name: &str| root.descendants().find(|n| n.tag_name().name() == name);
        let font = |name: &str| {
            find(name)
                .and_then(|n| child(n, "latin"))
                .and_then(|n| attr(n, "typeface"))
                .filter(|f| !f.trim().is_empty())
                .map(str::to_string)
        };
        let colours = find("clrScheme").into_iter().flat_map(elements);
        Self {
            major: font("majorFont"),
            minor: font("minorFont"),
            colours: colours
                .filter_map(|n| {
                    let c = elements(n).next()?;
                    let value = attr(c, "lastClr").or_else(|| attr(c, "val"))?;
                    Some((n.tag_name().name().to_string(), any_colour(value)?))
                })
                .collect(),
        }
    }

    pub(super) fn colour(&self, name: &str) -> Option<&String> {
        let name = match name {
            "bg1" | "background1" => "lt1",
            "tx1" | "text1" => "dk1",
            "bg2" | "background2" => "lt2",
            "tx2" | "text2" => "dk2",
            "hyperlink" => "hlink",
            name => name,
        };
        self.colours.get(name)
    }

    /// The colour in a drawing's `solidFill`, with what it does to one of
    /// the theme's.
    pub(super) fn fill(&self, solid: Node) -> Option<String> {
        let c = elements(solid).next()?;
        let mut colour = match c.tag_name().name() {
            "schemeClr" => self.colour(attr(c, "val")?)?.clone(),
            "sysClr" => any_colour(attr(c, "lastClr")?)?,
            _ => any_colour(attr(c, "val")?)?,
        };
        for change in elements(c) {
            let Some(by) = attr(change, "val").and_then(|v| v.parse::<f64>().ok()) else {
                continue;
            };
            let by = (by / 100_000.0).clamp(0.0, 4.0);
            colour = match change.tag_name().name() {
                "lumMod" => lighter(&colour, |l| l * by),
                "lumOff" => lighter(&colour, |l| l + by),
                "shade" => mixed(&colour, "000000", by),
                "tint" => mixed(&colour, "ffffff", by),
                _ => colour,
            };
        }
        Some(colour)
    }
}

fn parts(colour: &str) -> [f64; 3] {
    [0, 2, 4].map(|i| f64::from(u8::from_str_radix(&colour[i..i + 2], 16).unwrap_or(0)) / 255.0)
}

fn hex(parts: [f64; 3]) -> String {
    parts
        .map(|p| format!("{:02x}", (p.clamp(0.0, 1.0) * 255.0).round() as u8))
        .concat()
}

/// `share` of a colour, and the rest of `other`.
pub(super) fn mixed(colour: &str, other: &str, share: f64) -> String {
    let (a, b) = (parts(colour), parts(other));
    hex([0, 1, 2].map(|i| a[i] * share + b[i] * (1.0 - share)))
}

/// A colour with its lightness, as in hue, saturation and lightness, changed.
fn lighter(colour: &str, change: impl Fn(f64) -> f64) -> String {
    let p = parts(colour);
    let (most, least) = (
        p.iter().copied().fold(0.0, f64::max),
        p.iter().copied().fold(1.0, f64::min),
    );
    let light = (most + least) / 2.0;
    let new = change(light).clamp(0.0, 1.0);
    // Each part's distance from the lightness grows and shrinks with the
    // room there is for it.
    let room = |l: f64| 1.0 - (2.0 * l - 1.0).abs();
    let by = if room(light) > 0.0 {
        room(new) / room(light)
    } else {
        0.0
    };
    hex(p.map(|c| new + (c - light) * by))
}

/// The space between lines, as Word has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Lines {
    /// So many times the font's own.
    Times(f64),
    /// From one line to the next, in points.
    Points(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Side {
    Left,
    Centre,
    Right,
    Both,
}

/// A line along an edge: its width in points, its colour, and how far off
/// the words are in points.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rule {
    pub(super) width: f64,
    pub(super) colour: String,
    pub(super) space: f64,
}

/// How text looks. `None` says nothing. Lengths are in points.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Face {
    pub(super) font: Option<String>,
    pub(super) size: Option<f64>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) caps: Option<bool>,
    pub(super) hidden: Option<bool>,
    pub(super) colour: Option<String>,
    // Of paragraphs.
    pub(super) before: Option<f64>,
    pub(super) after: Option<f64>,
    pub(super) lines: Option<Lines>,
    pub(super) side: Option<Side>,
    pub(super) left: Option<f64>,
    pub(super) right: Option<f64>,
    pub(super) over_line: Option<Rule>,
    pub(super) under_line: Option<Rule>,
    pub(super) fill: Option<String>,
    /// Where tabs go to: how far across, and to which side of it.
    pub(super) tabs: Vec<(f64, Option<Side>)>,
    pub(super) numbered: Option<(String, usize)>,
}

/// A length in twentieths of a point, as points.
pub(super) fn points(node: Node, name: &str) -> Option<f64> {
    twips(node, name)
        .map(|cm| cm / 2.54 * 72.0)
        .filter(|p| p.abs() < 2000.0)
}

pub(super) fn rule(node: Node) -> Option<Rule> {
    if !is_on(node) || attr(node, "val") == Some("nil") {
        return None;
    }
    let number = |name: &str| attr(node, name).and_then(|v| v.parse::<f64>().ok());
    Some(Rule {
        // In eighths of a point.
        width: (number("sz").unwrap_or(4.0) / 8.0).clamp(0.25, 12.0),
        colour: attr(node, "color")
            .and_then(any_colour)
            .unwrap_or_else(|| "000000".into()),
        space: number("space").unwrap_or(0.0).clamp(0.0, 31.0),
    })
}

impl Face {
    pub(super) fn read(run: Option<Node>, paragraph: Option<Node>, theme: &Theme) -> Self {
        let mut out = Self::default();
        for n in run.into_iter().flat_map(elements) {
            let on = Some(is_on(n));
            match n.tag_name().name() {
                "rFonts" => {
                    let themed = attr(n, "asciiTheme").or_else(|| attr(n, "hAnsiTheme"));
                    out.font = match themed {
                        Some(t) if t.starts_with("major") => theme.major.clone(),
                        Some(_) => theme.minor.clone(),
                        None => None,
                    }
                    .or_else(|| {
                        let name = attr(n, "ascii").or_else(|| attr(n, "hAnsi"))?;
                        (!name.trim().is_empty()).then(|| name.trim().to_string())
                    });
                }
                "sz" => out.size = half_points(n),
                "b" => out.bold = on,
                "i" => out.italic = on,
                "caps" => out.caps = on,
                "vanish" => out.hidden = on,
                "color" => {
                    let value = attr(n, "val").and_then(any_colour);
                    let themed = || attr(n, "themeColor").and_then(|t| theme.colour(t)).cloned();
                    // "auto" is black.
                    out.colour = value.or_else(themed).or_else(|| Some("000000".into()));
                }
                _ => {}
            }
        }
        for n in paragraph.into_iter().flat_map(elements) {
            match n.tag_name().name() {
                "spacing" => {
                    let space = |name: &str| points(n, name).filter(|p| *p >= 0.0);
                    out.before = space("before");
                    out.after = space("after");
                    out.lines = match attr(n, "lineRule") {
                        Some("exact") => space("line").map(Lines::Points),
                        // "At least" is less than most lines are high.
                        Some("atLeast") => Some(Lines::Times(1.0)),
                        // In 240ths of a line, which are twelve points.
                        _ => space("line").map(|p| Lines::Times(p / 12.0)),
                    };
                }
                "jc" => {
                    out.side = match attr(n, "val") {
                        Some("center") => Some(Side::Centre),
                        Some("right" | "end") => Some(Side::Right),
                        Some("both" | "distribute") => Some(Side::Both),
                        _ => Some(Side::Left),
                    }
                }
                "ind" => {
                    out.left = points(n, "left").or_else(|| points(n, "start"));
                    out.right = points(n, "right").or_else(|| points(n, "end"));
                }
                "pBdr" => {
                    out.over_line = child(n, "top").and_then(rule);
                    out.under_line = child(n, "bottom").and_then(rule);
                }
                "shd" => out.fill = attr(n, "fill").and_then(any_colour),
                "tabs" => {
                    for t in elements(n) {
                        let Some(at) = points(t, "pos") else { continue };
                        let side = match attr(t, "val") {
                            // Takes one of the style's away.
                            Some("clear") => None,
                            Some("center") => Some(Side::Centre),
                            Some("right" | "end" | "decimal") => Some(Side::Right),
                            Some("bar") => continue,
                            _ => Some(Side::Left),
                        };
                        out.tabs.push((at, side));
                    }
                }
                "numPr" => out.numbered = crate::docx::styles::list_of(n.parent().unwrap_or(n)),
                _ => {}
            }
        }
        out
    }

    /// This over `under`.
    pub(super) fn over(self, under: &Self) -> Self {
        let mut tabs = under.tabs.clone();
        for (at, side) in self.tabs {
            tabs.retain(|(there, _)| (there - at).abs() > 0.5);
            tabs.push((at, side));
        }
        tabs.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            font: self.font.or_else(|| under.font.clone()),
            size: self.size.or(under.size),
            bold: self.bold.or(under.bold),
            italic: self.italic.or(under.italic),
            caps: self.caps.or(under.caps),
            hidden: self.hidden.or(under.hidden),
            colour: self.colour.or_else(|| under.colour.clone()),
            before: self.before.or(under.before),
            after: self.after.or(under.after),
            lines: self.lines.or(under.lines),
            side: self.side.or(under.side),
            left: self.left.or(under.left),
            right: self.right.or(under.right),
            over_line: self.over_line.or_else(|| under.over_line.clone()),
            under_line: self.under_line.or_else(|| under.under_line.clone()),
            fill: self.fill.or_else(|| under.fill.clone()),
            tabs,
            numbered: self.numbered.or_else(|| under.numbered.clone()),
        }
    }
}

/// Every style's look, whole.
#[derive(Debug, Default)]
pub(super) struct Faces {
    by_id: HashMap<String, Face>,
    /// The id of each of Word's own styles, by its name in lower case.
    names: HashMap<String, String>,
    /// Ordinary text.
    pub(super) normal: Face,
    /// The fonts that the file says are without serifs.
    pub(super) sans: Vec<String>,
    /// Every font that the template asks for, as it is written.
    pub(super) asked: RefCell<Vec<String>>,
}

/// Fonts without serifs that many files ask for and not all say so of.
const SANS: &str = "arial|aptos|avenir|avenir next|calibri|candara|century gothic|corbel|franklin gothic book|\
    frutiger|futura|gill sans mt|gotham|helvetica|helvetica neue|inter|lato|montserrat|\
    myriad pro|poppins|proxima nova|raleway|roboto|segoe ui|tahoma|trebuchet ms|univers|verdana";

impl Faces {
    pub(super) fn read(root: Node, theme: &Theme) -> Self {
        let defaults = child(root, "docDefaults");
        let default = |outer: &str, inner: &str| {
            defaults
                .and_then(|d| child(d, outer))
                .and_then(|n| child(n, inner))
        };
        let plain = Face::read(
            default("rPrDefault", "rPr"),
            default("pPrDefault", "pPr"),
            theme,
        );
        let styles: HashMap<&str, Node> = elements(root)
            .filter(|n| n.tag_name().name() == "style")
            .filter_map(|n| Some((attr(n, "styleId")?, n)))
            .collect();
        let mut out = Self {
            normal: plain.clone(),
            ..Self::default()
        };
        for (id, style) in &styles {
            let character = attr(*style, "type") == Some("character");
            let mut face = Face::default();
            let mut next = Some(*style);
            // A style based on itself, by way of others, goes on for ever.
            for _ in 0..20 {
                let Some(s) = next else { break };
                face = face.over(&Face::read(child(s, "rPr"), child(s, "pPr"), theme));
                next = child(s, "basedOn")
                    .and_then(|b| attr(b, "val"))
                    .and_then(|b| styles.get(b).copied());
            }
            if !character {
                face = face.over(&plain);
                if matches!(attr(*style, "default"), Some("1" | "true" | "on"))
                    && attr(*style, "type") == Some("paragraph")
                {
                    out.normal = face.clone();
                }
            }
            if let Some(name) = child(*style, "name").and_then(|n| attr(n, "val")) {
                out.names.insert(name.to_lowercase(), (*id).to_string());
            }
            out.by_id.insert((*id).to_string(), face);
        }
        out
    }

    /// `font` as Typst has it, with one like it for a computer without it.
    pub(super) fn stack(&self, font: &str) -> String {
        let mut asked = self.asked.borrow_mut();
        if !asked.iter().any(|f| f == font) {
            asked.push(font.to_string());
        }
        let name = font.to_lowercase();
        let sans = self.sans.iter().any(|f| f == font)
            || name.contains("sans")
            || SANS.split('|').any(|f| name == f);
        let like = if sans {
            "Source Sans 3"
        } else {
            "Source Serif 4"
        };
        format!("({}, \"{like}\")", string(font))
    }

    pub(super) fn id(&self, id: &str) -> Option<&Face> {
        self.by_id.get(id)
    }

    /// One of Word's own styles, such as "heading 1".
    pub(super) fn named(&self, name: &str) -> Option<&Face> {
        self.by_id.get(self.names.get(name)?)
    }
}
