// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lists of a rich text file: those in the table at its start, and those
//! of older files, where each paragraph says how it is numbered.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::look::{Known, Run};
use crate::odt::write::escaped;

/// Lists of older files count from here, past any of the others.
const OLDER: i32 = 100_000;

/// One level of a list.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Level {
    /// How it counts, by Word's number for that.
    pub(super) counts: i32,
    pub(super) start: i32,
    /// `%1.`, as Word writes it.
    pub(super) shape: String,
    pub(super) font: Option<i32>,
    pub(super) left: i32,
    pub(super) first: i32,
}

/// What Word calls the way of counting `n`.
fn way(n: i32) -> &'static str {
    match n {
        0 | 22 => "decimal",
        1 => "upperRoman",
        2 => "lowerRoman",
        3 => "upperLetter",
        4 => "lowerLetter",
        5 => "ordinal",
        6 => "cardinalText",
        7 => "ordinalText",
        23 => "bullet",
        255 => "none",
        _ => "decimal",
    }
}

pub(super) const BULLET: i32 = 23;

/// The number that a paragraph of an older file has.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Numbered {
    pub(super) level: Level,
    pub(super) before: String,
    pub(super) after: String,
}

/// What the text calls a list.
#[derive(Debug, Default)]
pub(super) struct Named {
    pub(super) name: i32,
    pub(super) list: i32,
    /// The level that is being read, from the one after it.
    pub(super) level: i32,
    /// Those that start at another number here.
    pub(super) starts: Vec<(i32, i32)>,
}

#[derive(Debug, Default)]
pub(super) struct Lists {
    pub(super) by_id: HashMap<i32, Vec<Level>>,
    /// The list that each number in the text stands for, and where levels of
    /// it start.
    pub(super) named: HashMap<i32, (i32, Vec<(i32, i32)>)>,
    older: Vec<Level>,
    /// What the last number of an older list was, and how many of them there
    /// are.
    last: Option<(Numbered, i32)>,
}

impl Lists {
    /// The list for a paragraph of an older file that is numbered `said`, and
    /// which its file shows as `shown`. `set_in` is how far.
    pub(super) fn older(&mut self, said: &Numbered, shown: &str, set_in: (i32, i32)) -> i32 {
        let digits: String = shown.chars().filter(char::is_ascii_digit).collect();
        let starts = digits.parse() == Ok(said.level.start);
        if let Some((last, list)) = &self.last
            && last == said
            && !(starts && said.level.counts != BULLET)
        {
            return *list;
        }
        let list = OLDER + i32::try_from(self.older.len()).unwrap_or(0);
        self.older.push(Level {
            shape: match said.level.counts {
                BULLET => said.before.clone(),
                _ => format!("{}%1{}", said.before, said.after),
            },
            left: set_in.0,
            first: set_in.1,
            ..said.level.clone()
        });
        self.last = Some((said.clone(), list));
        list
    }

    /// How far each level is set in, by what paragraphs call it.
    pub(super) fn set_in(&self) -> HashMap<(i32, i32), (i32, i32)> {
        let mut out = HashMap::new();
        for (name, (id, _)) in &self.named {
            for (n, level) in (0..).zip(self.by_id.get(id).into_iter().flatten()) {
                out.insert((*name, n), (level.left, level.first));
            }
        }
        for (level, name) in self.older.iter().zip(OLDER..) {
            out.insert((name, 0), (level.left, level.first));
        }
        out
    }

    pub(super) fn written(&self, known: &Known) -> String {
        let mut lists: Vec<(i32, &[Level])> = Vec::new();
        lists.extend(self.by_id.iter().map(|(id, levels)| (*id, &levels[..])));
        let older = self.older.chunks(1).zip(OLDER..);
        lists.extend(older.map(|(level, id)| (id, level)));
        lists.sort_unstable_by_key(|(id, _)| *id);
        let mut out = String::new();
        for (id, levels) in lists {
            let _ = write!(out, "<w:abstractNum w:abstractNumId=\"{id}\">");
            for (n, level) in levels.iter().enumerate() {
                let run = Run {
                    font: level.font.unwrap_or(known.plain.font),
                    ..known.plain.clone()
                };
                let _ = write!(
                    out,
                    "<w:lvl w:ilvl=\"{n}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{}\"/><w:lvlText w:val=\"{}\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"{}\"/></w:pPr><w:rPr>{}</w:rPr></w:lvl>",
                    level.start,
                    way(level.counts),
                    escaped(&level.shape),
                    level.left,
                    -level.first,
                    run.written(&known.plain, known)
                );
            }
            out += "</w:abstractNum>";
        }
        let mut named: Vec<_> = self.named.iter().collect();
        named.sort_unstable_by_key(|(name, _)| **name);
        for (name, (id, starts)) in named {
            let _ = write!(
                out,
                "<w:num w:numId=\"{name}\"><w:abstractNumId w:val=\"{id}\"/>"
            );
            for (level, start) in starts {
                let _ = write!(
                    out,
                    "<w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride>"
                );
            }
            out += "</w:num>";
        }
        for (_, id) in self.older.iter().zip(OLDER..) {
            let _ = write!(
                out,
                "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{id}\"/></w:num>"
            );
        }
        out
    }
}
