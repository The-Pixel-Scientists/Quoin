// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lists of an OpenDocument file, numbered as Word numbers its own.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use roxmltree::Node;

use super::look::{StyleNode, in_twips};
use super::write::escaped;
use crate::xml::{attr, child, elements};

/// Word has no more levels than this.
pub(super) const LEVELS: usize = 9;

#[derive(Default)]
pub(super) struct Lists {
    /// Each style once, by where it stands in the file.
    kinds: Vec<usize>,
    /// Which levels of each have a number or a bullet.
    signed: Vec<[bool; LEVELS]>,
    abstracts: String,
    numbers: String,
    count: usize,
    /// The last list in each style, and those with a name of their own, for
    /// others that go on from them.
    last: HashMap<usize, usize>,
    named: HashMap<String, usize>,
}

/// A list that is being read.
#[derive(Clone, Copy)]
pub(super) struct List {
    pub(super) number: usize,
    kind: usize,
}

impl Lists {
    /// The style's place among those known, which it is given if it is new.
    fn kind(&mut self, style: StyleNode) -> usize {
        let at = style.range().start;
        if let Some(known) = self.kinds.iter().position(|k| *k == at) {
            return known;
        }
        let kind = self.kinds.len();
        self.kinds.push(at);
        let said: BTreeMap<usize, Node> = elements(style)
            .filter_map(|n| Some((attr(n, "level")?.parse().ok()?, n)))
            .collect();
        let mut signed = [false; LEVELS];
        let mut levels = String::new();
        for level in 1..=LEVELS {
            // One that nothing is said of is like the last before it.
            let Some((from, n)) = said.range(..=level).next_back() else {
                continue;
            };
            let (text, on) = level_of(*n, level, level - from);
            levels += &text;
            signed[level - 1] = on;
        }
        self.signed.push(signed);
        let _ = write!(
            self.abstracts,
            "<w:abstractNum w:abstractNumId=\"{kind}\">{levels}</w:abstractNum>"
        );
        kind
    }

    /// The list that `node` is, in `style`: a new one, or one that goes on.
    pub(super) fn begin(&mut self, node: Node, style: StyleNode) -> List {
        let kind = self.kind(style);
        let named = attr(node, "continue-list").and_then(|id| self.named.get(id).copied());
        let goes_on = attr(node, "continue-numbering") == Some("true");
        let before = named.or_else(|| self.last.get(&kind).copied().filter(|_| goes_on));
        let number = before.unwrap_or_else(|| self.number(kind));
        self.last.insert(kind, number);
        if let Some(id) = attr(node, "id") {
            self.named.insert(id.to_owned(), number);
        }
        List { number, kind }
    }

    /// Whether `list` is in `style`.
    pub(super) fn is_kind(&self, list: List, style: StyleNode) -> bool {
        self.kinds.get(list.kind) == Some(&style.range().start)
    }

    /// The list that the headings of the document count in.
    pub(super) fn headings(&mut self, style: StyleNode) -> List {
        let kind = self.kind(style);
        let number = self.last.get(&kind).copied();
        let number = number.unwrap_or_else(|| self.number(kind));
        self.last.insert(kind, number);
        List { number, kind }
    }

    /// One that starts its count again.
    fn number(&mut self, kind: usize) -> usize {
        self.count += 1;
        let again: String = (0..LEVELS)
            .map(|l| {
                format!(
                    "<w:lvlOverride w:ilvl=\"{l}\"><w:startOverride w:val=\"1\"/></w:lvlOverride>"
                )
            })
            .collect();
        // The first in a style starts where that says.
        let again = if self.last.contains_key(&kind) {
            again
        } else {
            String::new()
        };
        let _ = write!(
            self.numbers,
            "<w:num w:numId=\"{0}\"><w:abstractNumId w:val=\"{kind}\"/>{again}</w:num>",
            self.count
        );
        self.count
    }

    /// The setting of a paragraph at `level` of `list`, from 0, where that has
    /// a number or a bullet.
    pub(super) fn sign(&self, list: List, level: usize) -> Option<String> {
        let level = level.min(LEVELS - 1);
        self.signed[list.kind][level].then(|| {
            format!(
                "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                list.number
            )
        })
    }

    pub(super) fn written(&self) -> String {
        format!("{}{}", self.abstracts, self.numbers)
    }
}

/// Word's `<w:lvl>` for level `level` of a style, from 1, and whether it has a
/// number or a bullet. `n` is what is said of it, or of the one so much
/// `further` out.
fn level_of(n: Node, level: usize, further: usize) -> (String, bool) {
    let is = |name: &str| attr(n, name).unwrap_or_default();
    let (format, text) = match n.tag_name().name() {
        "list-level-style-bullet" => ("bullet", is("bullet-char").to_owned()),
        "list-level-style-image" => ("bullet", "•".to_owned()),
        _ => {
            let format = match is("num-format") {
                "1" => "decimal",
                "a" => "lowerLetter",
                "A" => "upperLetter",
                "i" => "lowerRoman",
                "I" => "upperRoman",
                _ => "none",
            };
            let shown: usize = is("display-levels").parse().unwrap_or(1);
            let from = (level + 1).saturating_sub(shown.max(1)).max(1);
            let numbers: Vec<String> = (from..=level).map(|l| format!("%{l}")).collect();
            let text = match attr(n, "num-list-format") {
                Some(whole) if further == 0 => counted(whole),
                _ => {
                    let (before, after) = (is("num-prefix"), is("num-suffix"));
                    format!("{before}{}{after}", numbers.join("."))
                }
            };
            (
                format,
                if format == "none" {
                    String::new()
                } else {
                    text
                },
            )
        }
    };
    let place = child(n, "list-level-properties");
    let aligned = place.and_then(|p| child(p, "list-level-label-alignment"));
    let length = |n: Option<Node>, name: &str| in_twips(n.and_then(|n| attr(n, name)));
    let (left, first) = match length(aligned, "margin-left") {
        Some(left) => (left, length(aligned, "text-indent").unwrap_or(0)),
        // As files from before 2008 have it.
        None => {
            let wide = length(place, "min-label-width").unwrap_or(0);
            (length(place, "space-before").unwrap_or(0) + wide, -wide)
        }
    };
    let left = left + 360 * further as i64;
    let start = attr(n, "start-value").and_then(|s| s.parse::<u32>().ok());
    let xml = format!(
        "<w:lvl w:ilvl=\"{}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{}\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"{}\"/></w:pPr></w:lvl>",
        level - 1,
        start.unwrap_or(1),
        escaped(&text),
        (-first).max(0)
    );
    (xml, format != "none")
}

/// `%1%.%2%.` as Word has it: `%1.%2.`
fn counted(whole: &str) -> String {
    let mut out = String::new();
    let mut rest = whole;
    while let Some((before, after)) = rest.split_once('%') {
        out += before;
        match after.split_once('%') {
            Some((level, after)) if level.parse::<usize>().is_ok() => {
                out.push('%');
                out += level;
                rest = after;
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_number_says_its_levels_as_word_does() {
        assert_eq!(super::counted("%1%.%2%."), "%1.%2.");
        assert_eq!(super::counted("Part %1%:"), "Part %1:");
        assert_eq!(super::counted("100%"), "100%");
    }
}
