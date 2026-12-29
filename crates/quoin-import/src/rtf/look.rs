// SPDX-License-Identifier: AGPL-3.0-or-later
//! How words and paragraphs look. A rich text file says all of it for each
//! paragraph, where a Word file says how one differs from its style.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::letters::{family, language};
use crate::odt::write::escaped;

/// How words look. The numbers are those of the file.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Run {
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) underline: bool,
    pub(super) strike: bool,
    pub(super) capitals: bool,
    pub(super) small: bool,
    pub(super) hidden: bool,
    /// Taken out while changes were tracked.
    pub(super) deleted: bool,
    /// Up as in 1st, or down as in H₂O.
    pub(super) raised: i32,
    /// In half points.
    pub(super) size: i32,
    pub(super) font: i32,
    pub(super) colour: i32,
    pub(super) behind: i32,
    pub(super) highlight: i32,
    pub(super) language: i32,
    /// Its style for words.
    pub(super) style: Option<i32>,
}

/// How a paragraph looks, in twentieths of a point.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Para {
    pub(super) style: i32,
    pub(super) side: Side,
    pub(super) left: i32,
    pub(super) right: i32,
    pub(super) first: i32,
    pub(super) before: i32,
    pub(super) after: i32,
    /// How far lines are apart, and whether that is in lines.
    pub(super) line: i32,
    pub(super) in_lines: bool,
    pub(super) keeps: bool,
    pub(super) with_next: bool,
    pub(super) new_page: bool,
    pub(super) from_right: bool,
    pub(super) level: Option<i32>,
    /// Its list, and how deep it is in that.
    pub(super) list: Option<(i32, i32)>,
    pub(super) in_table: bool,
    /// How many tables it is in.
    pub(super) depth: i32,
    pub(super) tabs: Vec<Tab>,
    pub(super) lines: [Line; 4],
    pub(super) behind: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(super) enum Side {
    #[default]
    Left,
    Middle,
    Right,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Tab {
    pub(super) at: i32,
    pub(super) kind: &'static str,
    pub(super) leader: &'static str,
}

/// A line at one side of a paragraph or cell.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Line {
    pub(super) said: bool,
    pub(super) drawn: bool,
    pub(super) wide: i32,
    pub(super) colour: i32,
}

pub(super) const TOP: usize = 0;
pub(super) const LEFT: usize = 1;
pub(super) const BOTTOM: usize = 2;
pub(super) const RIGHT: usize = 3;
pub(super) const SIDES: [&str; 4] = ["top", "left", "bottom", "right"];

/// The lines in `lines` that the file says something of, as Word has them.
pub(super) fn lines_written(lines: &[Line], names: &[&str], known: &Known) -> String {
    let mut out = String::new();
    for (line, name) in lines.iter().zip(names).filter(|(l, _)| l.said) {
        // In eighths of a point there.
        let wide = (line.wide.max(0) * 8 / 20).max(2);
        let colour = known.colour(line.colour).unwrap_or("auto");
        let _ = match line.drawn {
            true => write!(
                out,
                "<w:{name} w:val=\"single\" w:sz=\"{wide}\" w:color=\"{colour}\"/>"
            ),
            false => write!(out, "<w:{name} w:val=\"nil\"/>"),
        };
    }
    out
}

/// A style of the file.
#[derive(Debug, Clone, Default)]
pub(super) struct Style {
    pub(super) name: String,
    pub(super) of_words: bool,
    pub(super) based_on: Option<i32>,
    pub(super) next: Option<i32>,
    pub(super) run: Run,
    pub(super) para: Para,
}

/// What the start of a file lists for the rest of it.
#[derive(Debug, Default)]
pub(super) struct Known {
    /// The name of each font, and its code page.
    pub(super) fonts: HashMap<i32, (String, Option<i32>, bool)>,
    pub(super) colours: Vec<Option<String>>,
    pub(super) styles: HashMap<i32, Style>,
    /// How far each level of each list is set in, by [`Para::list`].
    pub(super) set_in: HashMap<(i32, i32), (i32, i32)>,
    /// How words look that nothing is said of.
    pub(super) plain: Run,
}

impl Known {
    pub(super) fn colour(&self, n: i32) -> Option<&str> {
        let at = usize::try_from(n).ok()?;
        self.colours.get(at)?.as_deref()
    }

    pub(super) fn font(&self, n: i32) -> Option<String> {
        let (name, ..) = self.fonts.get(&n)?;
        (!name.is_empty()).then(|| family(name))
    }

    /// How the words of a paragraph look in the style `para`, with what the
    /// style for words `words` adds.
    pub(super) fn under(&self, para: i32, words: Option<i32>) -> Run {
        let of = |n: i32| self.styles.get(&n);
        let mut under = of(para).map_or_else(|| self.plain.clone(), |s| s.run.clone());
        if let Some(added) = words.and_then(of) {
            under.add(&added.run, &self.plain);
        }
        under
    }
}

impl Run {
    /// Has each part of the look that `given` says something of be as it is
    /// in `other`, or only those that are as `given` has them.
    fn swap(&mut self, other: &Run, given: &Run, plain: &Run, as_given: bool) {
        macro_rules! swap {
            ($($of:ident),*) => {
                $(if (!as_given || self.$of == given.$of) && given.$of != plain.$of {
                    self.$of = other.$of;
                })*
            };
        }
        swap!(
            bold, italic, underline, strike, capitals, small, hidden, raised, size, font, colour,
            behind, highlight, language
        );
    }

    /// Takes on what is said in `over`, which is what differs from `plain`.
    pub(super) fn add(&mut self, over: &Run, plain: &Run) {
        self.swap(over, over, plain, false);
    }

    /// Leaves out what is still as `given`.
    pub(super) fn take_off(&mut self, given: &Run, plain: &Run) {
        self.swap(plain, given, plain, true);
    }

    /// What differs from `under`, as Word has it.
    pub(super) fn written(&self, under: &Run, known: &Known) -> String {
        let mut out = String::new();
        if let Some(style) = self.style.filter(|s| known.styles.contains_key(s)) {
            let _ = write!(out, "<w:rStyle w:val=\"c{style}\"/>");
        }
        if self.font != under.font
            && let Some(name) = known.font(self.font)
        {
            let name = escaped(&name);
            let _ = write!(
                out,
                "<w:rFonts w:ascii=\"{name}\" w:hAnsi=\"{name}\" w:cs=\"{name}\"/>"
            );
        }
        for (name, now, then) in [
            ("b", self.bold, under.bold),
            ("i", self.italic, under.italic),
            ("caps", self.capitals, under.capitals),
            ("smallCaps", self.small, under.small),
            ("strike", self.strike, under.strike),
            ("vanish", self.hidden, under.hidden),
        ] {
            match (now, then) {
                (true, false) => out += &format!("<w:{name}/>"),
                (false, true) => out += &format!("<w:{name} w:val=\"0\"/>"),
                _ => {}
            }
        }
        if self.colour != under.colour {
            let colour = known.colour(self.colour).unwrap_or("auto");
            let _ = write!(out, "<w:color w:val=\"{colour}\"/>");
        }
        if self.size != under.size && self.size > 0 {
            let _ = write!(out, "<w:sz w:val=\"{}\"/>", self.size);
        }
        if self.underline != under.underline {
            let kind = if self.underline { "single" } else { "none" };
            let _ = write!(out, "<w:u w:val=\"{kind}\"/>");
        }
        if self.behind != under.behind {
            let fill = known.colour(self.behind).unwrap_or("auto");
            let _ = write!(out, "<w:shd w:val=\"clear\" w:fill=\"{fill}\"/>");
        }
        if self.highlight != under.highlight {
            // Quoin has one colour for these.
            let kind = if self.highlight > 0 { "yellow" } else { "none" };
            let _ = write!(out, "<w:highlight w:val=\"{kind}\"/>");
        }
        if self.raised != under.raised {
            let way = match self.raised {
                0 => "baseline",
                n if n > 0 => "superscript",
                _ => "subscript",
            };
            let _ = write!(out, "<w:vertAlign w:val=\"{way}\"/>");
        }
        if self.language != under.language
            && let Some(language) = language(self.language)
        {
            let _ = write!(out, "<w:lang w:val=\"{language}\"/>");
        }
        out
    }
}

impl Para {
    /// Takes on what is said in `under` where nothing else is yet.
    pub(super) fn add(&mut self, under: &Para) {
        let usual = Para::default();
        macro_rules! take {
            ($($of:ident),*) => {
                $(if self.$of == usual.$of {
                    self.$of = under.$of.clone();
                })*
            };
        }
        take!(
            side, left, right, first, before, after, line, in_lines, keeps, with_next, new_page,
            from_right, level, list, tabs, lines, behind
        );
    }

    /// What differs from `under`, as Word has it.
    pub(super) fn written(&self, under: &Para, known: &Known) -> String {
        let mut out = String::new();
        let on = |now: bool, then: bool, name: &str| match (now, then) {
            (true, false) => format!("<w:{name}/>"),
            (false, true) => format!("<w:{name} w:val=\"0\"/>"),
            _ => String::new(),
        };
        out += &on(self.with_next, under.with_next, "keepNext");
        out += &on(self.keeps, under.keeps, "keepLines");
        out += &on(self.new_page, under.new_page, "pageBreakBefore");
        if self.list != under.list {
            let (list, level) = self.list.unwrap_or_default();
            let _ = write!(
                out,
                "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>"
            );
        }
        if self.lines != under.lines {
            let lines = lines_written(&self.lines, &SIDES, known);
            let _ = write!(out, "<w:pBdr>{lines}</w:pBdr>");
        }
        if self.behind != under.behind {
            let fill = known.colour(self.behind).unwrap_or("auto");
            let _ = write!(out, "<w:shd w:val=\"clear\" w:fill=\"{fill}\"/>");
        }
        if self.tabs != under.tabs {
            out += "<w:tabs>";
            let gone = |t: &&Tab| !self.tabs.iter().any(|own| own.at == t.at);
            for t in under.tabs.iter().filter(gone) {
                let _ = write!(out, "<w:tab w:val=\"clear\" w:pos=\"{}\"/>", t.at);
            }
            for Tab { at, kind, leader } in &self.tabs {
                let _ = write!(
                    out,
                    "<w:tab w:val=\"{kind}\" w:pos=\"{at}\" w:leader=\"{leader}\"/>"
                );
            }
            out += "</w:tabs>";
        }
        out += &on(self.from_right, under.from_right, "bidi");
        let apart = |p: &Para| (p.before, p.after, p.line, p.in_lines);
        if apart(self) != apart(under) {
            // A line of 240 is one of the font's own.
            let (line, rule) = match self.line {
                0 => (240, "auto"),
                n if self.in_lines => (n.abs(), "auto"),
                n if n < 0 => (-n, "exact"),
                n => (n, "atLeast"),
            };
            let _ = write!(
                out,
                "<w:spacing w:before=\"{}\" w:after=\"{}\" w:line=\"{line}\" w:lineRule=\"{rule}\"/>",
                self.before, self.after
            );
        }
        let set_in = |p: &Para| (p.left, p.right, p.first);
        let of_list = self.list.and_then(|l| known.set_in.get(&l));
        let usual = of_list.map_or(set_in(under), |(left, first)| (*left, 0, *first));
        if set_in(self) != usual {
            let (name, first) = match self.first {
                n if n < 0 => ("hanging", -n),
                n => ("firstLine", n),
            };
            let _ = write!(
                out,
                "<w:ind w:left=\"{}\" w:right=\"{}\" w:{name}=\"{first}\"/>",
                self.left, self.right
            );
        }
        if self.side != under.side {
            // What is said for a line from the right is the other way there.
            let way = match self.side {
                Side::Left => "left",
                Side::Middle => "center",
                Side::Right => "right",
                Side::Both => "both",
            };
            let _ = write!(out, "<w:jc w:val=\"{way}\"/>");
        }
        if let Some(level) = self.level.filter(|_| self.level != under.level) {
            let _ = write!(out, "<w:outlineLvl w:val=\"{level}\"/>");
        }
        out
    }
}
