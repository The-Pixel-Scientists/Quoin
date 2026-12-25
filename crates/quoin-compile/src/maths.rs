// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Maths for Word and PowerPoint: the MathML Typst writes, as Office's own
//! equations (OMML) that can be edited there, and as a line of text for
//! places that take only text.

use std::fmt::Write as _;

use typst_html::{HtmlElement, HtmlNode};

use crate::dom::{attr, escape, tag, text_of};
use crate::equation_numbers;

/// Which program the equation is for: each says "Cambria Math" its own way.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Office {
    Word,
    PowerPoint,
}

impl Office {
    fn font(self) -> &'static str {
        match self {
            Office::Word => {
                "<w:rPr><w:rFonts w:ascii=\"Cambria Math\" w:hAnsi=\"Cambria Math\"/></w:rPr>"
            }
            Office::PowerPoint => {
                "<a:rPr><a:latin typeface=\"Cambria Math\"/><a:ea typeface=\"Cambria Math\"/></a:rPr>"
            }
        }
    }
}

/// Whether the equation stands on a line of its own.
pub(crate) fn is_display(el: &HtmlElement) -> bool {
    attr(el, "display") == Some("block")
}

/// Unicode's mathematical italic letters as plain ones, since maths is set
/// italic anyway, and nothing for operators that are not seen.
pub(crate) fn plain_letter(c: char) -> Option<char> {
    let u = c as u32;
    match u {
        0x1D434..=0x1D44D => char::from_u32(u - 0x1D434 + 'A' as u32),
        0x1D44E..=0x1D467 => char::from_u32(u - 0x1D44E + 'a' as u32),
        0x210E => Some('h'),
        0x1D6E2..=0x1D6FA => char::from_u32(u - 0x1D6E2 + 0x391),
        0x1D6FC..=0x1D714 => char::from_u32(u - 0x1D6FC + 0x3B1),
        0x2061..=0x2064 => None,
        _ => Some(c),
    }
}

fn words(el: &HtmlElement) -> String {
    text_of(el)
        .trim()
        .chars()
        .filter_map(plain_letter)
        .collect()
}

fn parts(el: &HtmlElement) -> Vec<&HtmlElement> {
    el.children
        .iter()
        .filter_map(|c| match c {
            HtmlNode::Element(e) => Some(e),
            _ => None,
        })
        .collect()
}

const RELATIONS: &[&str] = &[
    "=", "≠", "≈", "≡", "≔", "∼", "≃", "≅", "∝", "<", ">", "≤", "≥", "≪", "≫", "→", "←", "↔", "⇒",
    "⇐", "⇔", "↦", "∈", "∉", "⊂", "⊆", "⊃", "⊇", ":", "|",
];
const SIGNS: &[&str] = &["+", "−", "-", "±", "∓", "×", "⋅", "·", "÷", "∘", "∩", "∪"];
/// Operators written large, with their limits above and below or beside.
const LARGE: &[&str] = &[
    "∑", "∏", "∐", "∫", "∬", "∭", "∮", "⋃", "⋂", "⋁", "⋀", "⨁", "⨂", "⨀",
];
const BRACES: &[&str] = &["⏞", "⏠", "⎴", "⏟", "⏡", "⎵"];
const OPENING: &[&str] = &["(", "[", "{", "⟨", "⌈", "⌊", "|", "‖", "⟦"];
const CLOSING: &[&str] = &[")", "]", "}", "⟩", "⌉", "⌋", "|", "‖", "⟧"];

// ---- A line of text ----

/// The equation as one line, such as `x² + (a + b)/2`.
pub(crate) fn line(el: &HtmlElement) -> String {
    let text = say(el);
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out = String::new();
    for word in words {
        // A minus with nothing before it to take from belongs to its number.
        let sign = ["−", "-", "±"].iter().any(|s| {
            out.strip_suffix(s).is_some_and(|before| {
                let before = before.trim_end();
                before.is_empty() || before.ends_with(['=', '(', '[', ',', ';', '<', '>', '≤', '≥'])
            })
        });
        if !out.is_empty() && !sign {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn say(el: &HtmlElement) -> String {
    let parts = parts(el);
    let arg = |i: usize| parts.get(i).map(|e| say(e)).unwrap_or_default();
    match tag(el).as_str() {
        "mi" | "mn" | "mtext" | "ms" => words(el),
        "mo" => {
            let text = words(el);
            if RELATIONS.contains(&text.as_str()) || SIGNS.contains(&text.as_str()) {
                format!(" {text} ")
            } else if text == "," || text.chars().count() > 1 {
                format!("{text} ")
            } else {
                text
            }
        }
        "mspace" => " ".into(),
        // One over the other with no line, as in a choice of k from n.
        "mfrac" if no_line(el) => format!("{}; {}", arg(0), arg(1)),
        "mfrac" => format!("{}/{}", held(&arg(0)), held(&arg(1))),
        "msqrt" => format!(
            "√{}",
            held(&parts.iter().map(|e| say(e)).collect::<String>())
        ),
        "mroot" => format!("{}√{}", raised(&arg(1)), held(&arg(0))),
        "msup" => format!("{}{}", held(&arg(0)), raised(&arg(1))),
        "msub" => format!("{}{}", held(&arg(0)), lowered(&arg(1))),
        "msubsup" => format!("{}{}{}", held(&arg(0)), lowered(&arg(1)), raised(&arg(2))),
        "mover" if attr(el, "accent") == Some("true") => arg(0),
        "munder" | "mover" if parts.get(1).is_some_and(|e| is_mark(e, BRACES)) => arg(0),
        "munder" => format!("{}{} ", arg(0).trim_end(), lowered(&arg(1))),
        "mover" => format!("{}{} ", arg(0).trim_end(), raised(&arg(1))),
        "munderover" => format!(
            "{}{}{} ",
            arg(0).trim_end(),
            lowered(&arg(1)),
            raised(&arg(2))
        ),
        "mmultiscripts" => {
            let split = parts.iter().position(|e| tag(e) == "mprescripts");
            let split = split.unwrap_or(parts.len());
            let pairs = |parts: &[&HtmlElement]| -> String {
                parts
                    .chunks(2)
                    .flat_map(|pair| {
                        let low = pair.first().map(|e| lowered(&say(e)));
                        [low, pair.get(1).map(|e| raised(&say(e)))]
                    })
                    .flatten()
                    .collect()
            };
            format!(
                "{}{}{}",
                pairs(&parts[(split + 1).min(parts.len())..]),
                arg(0),
                pairs(&parts[1.min(split)..split])
            )
        }
        "mtable" => parts.iter().map(|e| say(e)).collect::<Vec<_>>().join("; "),
        "mtr" => {
            // The columns of an aligned equation are one sentence.
            let between = if parts.len() == 2 { " " } else { ", " };
            parts
                .iter()
                .map(|e| say(e))
                .collect::<Vec<_>>()
                .join(between)
        }
        "mphantom" => String::new(),
        "semantics" => arg(0),
        _ => parts.iter().map(|e| say(e)).collect(),
    }
}

/// `text` in brackets, unless it is one thing already.
fn held(text: &str) -> String {
    let text = text.trim();
    let single = text.chars().all(char::is_alphanumeric)
        || text.chars().count() <= 1
        || (text.starts_with('(')
            && text.ends_with(')')
            && !text[1..text.len() - 1].contains(['(', ')']));
    if single {
        text.to_owned()
    } else {
        format!("({text})")
    }
}

fn raised(text: &str) -> String {
    script(text, '^', "0123456789+−-=()ni", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁼⁽⁾ⁿⁱ")
}

fn lowered(text: &str) -> String {
    script(
        text,
        '_',
        "0123456789+−-=()ijkmnx",
        "₀₁₂₃₄₅₆₇₈₉₊₋₋₌₍₎ᵢⱼₖₘₙₓ",
    )
}

/// `text` as small raised or lowered letters, where Unicode has them all.
fn script(text: &str, mark: char, from: &str, to: &str) -> String {
    let text = text.trim();
    let small: Option<String> = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| to.chars().nth(from.chars().position(|f| f == c)?))
        .collect();
    match small {
        Some(small) => small,
        None => format!("{mark}{}", held(text)),
    }
}

// ---- Office's equations ----

/// The equation as an `m:oMath` element, whose namespace `m` the caller's
/// document names.
pub(crate) fn omml(el: &HtmlElement, office: Office) -> String {
    let mut out = String::from("<m:oMath>");
    let inside = row(&parts(el), office);
    match equation_numbers::of(el) {
        // How Office keeps a number at the side of an equation: a "#" that
        // it does not show, in an array as wide as the line.
        Some(number) => {
            let _ = write!(
                out,
                "<m:eqArr><m:eqArrPr><m:maxDist m:val=\"1\"/></m:eqArrPr><m:e>{inside}{}{}</m:e></m:eqArr>",
                run("#", false, office),
                run(number, true, office)
            );
        }
        None => out.push_str(&inside),
    }
    out.push_str("</m:oMath>");
    out
}

/// What stands inside `<m:e>` and the like for one argument.
fn arg(parts: &[&HtmlElement], i: usize, office: Office) -> String {
    parts.get(i).map_or(String::new(), |e| {
        if tag(e) == "mrow" {
            row(&self::parts(e), office)
        } else {
            row(&[e], office)
        }
    })
}

fn run(text: &str, upright: bool, office: Office) -> String {
    if text.is_empty() {
        return String::new();
    }
    let style = if upright {
        "<m:rPr><m:sty m:val=\"p\"/></m:rPr>"
    } else {
        ""
    };
    format!(
        "<m:r>{style}{}<m:t xml:space=\"preserve\">{}</m:t></m:r>",
        office.font(),
        escape(text)
    )
}

fn is_mark(el: &HtmlElement, among: &[&str]) -> bool {
    tag(el) == "mo" && among.contains(&words(el).as_str())
}

/// Whether `el` is a function's name, such as `sin` or `lim` with its limit.
fn is_function(el: &HtmlElement) -> bool {
    match tag(el).as_str() {
        "mo" => {
            let text = words(el);
            text.chars().count() > 1 && text.chars().all(char::is_alphabetic)
        }
        "munder" | "msub" | "msup" | "msubsup" => {
            parts(el).first().is_some_and(|base| is_function(base))
        }
        _ => false,
    }
}

/// The large operator `el` is, with its limits, if it is one.
fn large(el: &HtmlElement) -> Option<(String, bool, Vec<&HtmlElement>)> {
    let parts = parts(el);
    let name = tag(el);
    let base = match name.as_str() {
        "mo" => el,
        "munder" | "mover" | "munderover" | "msub" | "msup" | "msubsup" => parts.first()?,
        _ => return None,
    };
    if !is_mark(base, LARGE) {
        return None;
    }
    Some((
        words(base),
        name.starts_with("mu") || name == "mover",
        parts,
    ))
}

fn row(parts: &[&HtmlElement], office: Office) -> String {
    let mut out = String::new();
    // A pair of brackets round everything grows with what is inside.
    if let [first, inner @ .., last] = parts
        && is_mark(first, OPENING)
        && (is_mark(last, CLOSING) || (parts.len() == 2 && tag(last) == "mtable"))
    {
        let (inner, end) = if is_mark(last, CLOSING) {
            (inner, words(last))
        } else {
            (&parts[1..], String::new())
        };
        let even = |list: &[&str], other: &[&str]| {
            let count = |among: &[&str]| inner.iter().filter(|e| is_mark(e, among)).count();
            count(list) == count(other)
        };
        // `(a)(b)` starts and ends with brackets that are not a pair.
        if even(OPENING, CLOSING) && !inner.first().is_some_and(|e| is_mark(e, CLOSING)) && {
            let mut depth = 0i32;
            inner.iter().all(|e| {
                if is_mark(e, &OPENING[..5]) {
                    depth += 1;
                } else if is_mark(e, &CLOSING[..5]) {
                    depth -= 1;
                }
                depth >= 0
            })
        } {
            let _ = write!(
                out,
                "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/></m:dPr><m:e>{}</m:e></m:d>",
                escape(&words(first)),
                escape(&end),
                row(inner, office)
            );
            return out;
        }
    }
    let mut i = 0;
    while i < parts.len() {
        let el = parts[i];
        i += 1;
        let Some((sign, stacked, limits)) = large(el) else {
            // A function's name holds on to what it is applied to.
            match parts.get(i) {
                Some(of) if is_function(el) && tag(of) != "mo" => {
                    i += 1;
                    let _ = write!(
                        out,
                        "<m:func><m:fName>{}</m:fName><m:e>{}</m:e></m:func>",
                        one(el, office),
                        one(of, office)
                    );
                }
                _ => out.push_str(&one(el, office)),
            }
            continue;
        };
        // What the operator works on runs to the next relation.
        let end = parts[i..]
            .iter()
            .position(|e| is_mark(e, RELATIONS))
            .map_or(parts.len(), |n| i + n);
        let name = tag(el);
        let (sub, sup) = match name.as_str() {
            "munder" | "msub" => (arg(&limits, 1, office), String::new()),
            "mover" | "msup" => (String::new(), arg(&limits, 1, office)),
            "munderover" | "msubsup" => (arg(&limits, 1, office), arg(&limits, 2, office)),
            _ => (String::new(), String::new()),
        };
        let hide = |what: &str, text: &str| {
            if text.is_empty() {
                format!("<m:{what}Hide m:val=\"1\"/>")
            } else {
                String::new()
            }
        };
        let _ = write!(
            out,
            "<m:nary><m:naryPr><m:chr m:val=\"{sign}\"/><m:limLoc m:val=\"{}\"/>{}{}</m:naryPr><m:sub>{sub}</m:sub><m:sup>{sup}</m:sup><m:e>{}</m:e></m:nary>",
            if stacked { "undOvr" } else { "subSup" },
            hide("sub", &sub),
            hide("sup", &sup),
            row(&parts[i..end], office)
        );
        i = end;
    }
    out
}

fn one(el: &HtmlElement, office: Office) -> String {
    let parts = parts(el);
    let at = |i: usize| arg(&parts, i, office);
    match tag(el).as_str() {
        "mi" => {
            let text = words(el);
            // Names of functions stand upright, single letters slant.
            let upright = text.chars().count() > 1 || attr(el, "mathvariant") == Some("normal");
            run(&text, upright, office)
        }
        "mn" => run(&words(el), true, office),
        "mo" => {
            let text = words(el);
            run(&text, is_function(el), office)
        }
        "mtext" | "ms" => run(&text_of(el), true, office),
        "mspace" => run(" ", true, office),
        "mfrac" => {
            let bar = if no_line(el) {
                "<m:fPr><m:type m:val=\"noBar\"/></m:fPr>"
            } else {
                ""
            };
            format!(
                "<m:f>{bar}<m:num>{}</m:num><m:den>{}</m:den></m:f>",
                at(0),
                at(1)
            )
        }
        "msqrt" => format!(
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>",
            row(&parts, office)
        ),
        "mroot" => format!(
            "<m:rad><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>",
            at(1),
            at(0)
        ),
        "msup" => format!(
            "<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>",
            at(0),
            at(1)
        ),
        "msub" => format!(
            "<m:sSub><m:e>{}</m:e><m:sub>{}</m:sub></m:sSub>",
            at(0),
            at(1)
        ),
        "msubsup" => format!(
            "<m:sSubSup><m:e>{}</m:e><m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
            at(0),
            at(1),
            at(2)
        ),
        "mover" => {
            let over = parts.get(1).map(|e| words(e)).unwrap_or_default();
            match over.as_str() {
                "¯" | "‾" | "\u{305}" => format!(
                    "<m:bar><m:barPr><m:pos m:val=\"top\"/></m:barPr><m:e>{}</m:e></m:bar>",
                    at(0)
                ),
                "⏞" | "⏠" | "⎴" => brace(&over, "top", &at(0)),
                _ if attr(el, "accent") == Some("true") => format!(
                    "<m:acc><m:accPr><m:chr m:val=\"{}\"/></m:accPr><m:e>{}</m:e></m:acc>",
                    escape(combining(&over)),
                    at(0)
                ),
                _ => format!(
                    "<m:limUpp><m:e>{}</m:e><m:lim>{}</m:lim></m:limUpp>",
                    at(0),
                    at(1)
                ),
            }
        }
        "munder" if parts.get(1).is_some_and(|e| is_mark(e, &["⏟", "⏡", "⎵"])) => {
            brace(&words(parts[1]), "bot", &at(0))
        }
        "munder" => format!(
            "<m:limLow><m:e>{}</m:e><m:lim>{}</m:lim></m:limLow>",
            at(0),
            at(1)
        ),
        "munderover" => format!(
            "<m:limUpp><m:e><m:limLow><m:e>{}</m:e><m:lim>{}</m:lim></m:limLow></m:e><m:lim>{}</m:lim></m:limUpp>",
            at(0),
            at(1),
            at(2)
        ),
        "mtable" => table(el, &parts, office),
        "mphantom" => format!("<m:phant><m:e>{}</m:e></m:phant>", row(&parts, office)),
        "semantics" => at(0),
        "annotation" | "annotation-xml" => String::new(),
        "mmultiscripts" => scripts(&parts, office),
        _ => row(&parts, office),
    }
}

fn no_line(fraction: &HtmlElement) -> bool {
    attr(fraction, "linethickness").is_some_and(|t| {
        let number = t.trim_end_matches(|c: char| c.is_alphabetic() || c == '%');
        number.parse::<f64>() == Ok(0.0)
    })
}

fn brace(sign: &str, side: &str, inner: &str) -> String {
    format!(
        "<m:groupChr><m:groupChrPr><m:chr m:val=\"{sign}\"/><m:pos m:val=\"{side}\"/></m:groupChrPr><m:e>{inner}</m:e></m:groupChr>"
    )
}

/// A matrix. Lines lined up at a relation are one too, with its columns
/// pushed together: every program reads that the same way, which is not so
/// for Office's own equation arrays.
fn table(el: &HtmlElement, rows: &[&HtmlElement], office: Office) -> String {
    let class = attr(el, "class").unwrap_or("");
    let is = |name: &str| class.split(' ').any(|c| c == name);
    let columns = rows.iter().map(|r| parts(r).len()).max().unwrap_or(0);
    let mut out = String::from("<m:m><m:mPr>");
    if is("aligned") {
        out.push_str("<m:cGpRule m:val=\"3\"/><m:cGp m:val=\"60\"/>");
    }
    out.push_str("<m:mcs>");
    for i in 0..columns {
        let side = if is("aligned") {
            ["right", "left"][i % 2]
        } else if is("cases") {
            "left"
        } else {
            "center"
        };
        let _ = write!(
            out,
            "<m:mc><m:mcPr><m:count m:val=\"1\"/><m:mcJc m:val=\"{side}\"/></m:mcPr></m:mc>"
        );
    }
    out.push_str("</m:mcs></m:mPr>");
    for line in rows {
        let cells = parts(line);
        out.push_str("<m:mr>");
        for i in 0..columns {
            let cell = cells.get(i).map(|c| parts(c)).unwrap_or_default();
            // LibreOffice wants something to the left of a relation, and
            // something in every cell. This is a space with no width.
            if cell.first().is_none_or(|e| is_mark(e, RELATIONS)) {
                let nothing = run("\u{200b}", true, office);
                let _ = write!(out, "<m:e>{nothing}{}</m:e>", row(&cell, office));
            } else {
                let _ = write!(out, "<m:e>{}</m:e>", row(&cell, office));
            }
        }
        out.push_str("</m:mr>");
    }
    out.push_str("</m:m>");
    out
}

/// Marks before and after a symbol, as chemists write them.
fn scripts(parts: &[&HtmlElement], office: Office) -> String {
    let split = parts
        .iter()
        .position(|e| tag(e) == "mprescripts")
        .unwrap_or(parts.len());
    let mut out = arg(parts, 0, office);
    for pair in parts[1.min(split)..split].chunks(2) {
        out = format!(
            "<m:sSubSup><m:e>{out}</m:e><m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
            arg(pair, 0, office),
            arg(pair, 1, office)
        );
    }
    for pair in parts[(split + 1).min(parts.len())..].chunks(2) {
        out = format!(
            "<m:sPre><m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>{out}</m:e></m:sPre>",
            arg(pair, 0, office),
            arg(pair, 1, office)
        );
    }
    out
}

/// Office names an accent by its combining character.
fn combining(accent: &str) -> &str {
    match accent {
        "^" | "ˆ" => "\u{302}",
        "~" | "˜" | "∼" => "\u{303}",
        "→" | "⃗" => "\u{20d7}",
        "←" => "\u{20d6}",
        "˙" | "." => "\u{307}",
        "¨" => "\u{308}",
        "´" => "\u{301}",
        "`" => "\u{300}",
        "ˇ" => "\u{30c}",
        "˘" => "\u{306}",
        other => other,
    }
}
