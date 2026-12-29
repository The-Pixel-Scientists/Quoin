// SPDX-License-Identifier: AGPL-3.0-or-later
//! Agreements in Word, whose clauses count under their headings (issue
//! #414). Word has one list for both, and its styles do not always say which
//! is which: many firms' files have whole clauses in "Heading 2", and others
//! have headings that are only items in bold. So the words are looked at, for
//! every paragraph at a level together.

use std::collections::{BTreeMap, HashMap};

use roxmltree::Node;

use super::Word;
use super::styles::{Look, Role};
use crate::xml::{attr, child};

/// The most words a heading is expected to have.
const LONGEST: usize = 14;

/// What the paragraphs at a level of a list turned out to be.
#[derive(Debug, Default)]
pub(super) struct Levels {
    /// By list, the first level of headings that are clauses, with all of
    /// those below it.
    clauses: HashMap<String, usize>,
    /// Lists whose first level is headings, though no style says so.
    headings: Vec<String>,
}

#[derive(Default)]
struct Level {
    paragraphs: usize,
    /// Those that read as sentences, and not as headings.
    sentences: usize,
    /// Those that stand out: in bold, or in capitals.
    strong: usize,
    /// Those with a heading's style.
    headings: usize,
    /// Those that the next level comes right after.
    over: usize,
    /// Their numbers have a word before them, as "Schedule 1" does, which
    /// nobody calls an item.
    named: bool,
}

/// Whether some words read as part of a text and not as a heading.
fn is_sentence(words: &str) -> bool {
    let words = words.trim_end();
    words.split_whitespace().count() > LONGEST
        || words.ends_with(['.', ';', ':', ','])
        || words.ends_with(" and")
        || words.ends_with(" or")
}

fn is_capitals(words: &str) -> bool {
    words.chars().any(char::is_uppercase) && !words.chars().any(char::is_lowercase)
}

impl Word<'_> {
    /// The list that `id` counts in, which several ids can share, and
    /// whether the numbers at `level` have those of the level above in them.
    fn counts_under(&self, id: &str, level: usize) -> Option<String> {
        self.numbering
            .is_under(id, level)
            .then(|| self.numbering.kind(id).to_owned())
    }

    /// Looks through the paragraphs of the text itself.
    pub(super) fn find_clauses(&mut self, body: Node) {
        let mut found: BTreeMap<(String, usize), Level> = BTreeMap::new();
        let mut last: Option<(String, usize)> = None;
        let in_table = |n: &Node| n.ancestors().any(|a| a.tag_name().name() == "tbl");
        let paragraphs = body
            .descendants()
            .filter(|n| n.tag_name().name() == "p" && !in_table(n));
        for node in paragraphs {
            let settings = child(node, "pPr");
            let style = settings.and_then(|p| child(p, "pStyle"));
            let style = style
                .and_then(|s| attr(s, "val"))
                .or(self.styles.normal.as_deref());
            let texts = (node.descendants())
                .filter(|n| n.tag_name().name() == "t")
                .filter_map(|n| n.text());
            let words: String = texts.collect();
            if words.trim().is_empty() {
                continue;
            }
            let Some((id, level)) = self.list_of(style, settings) else {
                last = None;
                continue;
            };
            let here = (self.numbering.kind(&id).to_owned(), level);
            if let Some(above) = last.take().filter(|l| l.0 == here.0 && l.1 + 1 == level)
                && self.numbering.is_under(&id, level)
                && let Some(above) = found.get_mut(&above)
            {
                above.over += 1;
            }
            let role = self.role_of(style, settings);
            let named = level == 0 && self.numbering.is_named(&id);
            let level = found.entry(here.clone()).or_default();
            level.named |= named;
            level.paragraphs += 1;
            level.sentences += usize::from(is_sentence(&words));
            level.headings += usize::from(matches!(role, Role::Heading(_)));
            let of_style = style.is_some_and(|s| self.styles.look(s).bold == Some(true));
            let bold = |run: Node| {
                let own = Look::read(child(run, "rPr"), None).bold;
                let spoken = run.descendants().filter_map(|n| n.text());
                own.unwrap_or(of_style) || spoken.collect::<String>().trim().is_empty()
            };
            let mut runs = node.descendants().filter(|n| n.tag_name().name() == "r");
            level.strong += usize::from(is_capitals(&words) || runs.all(bold));
            last = Some(here);
        }
        for ((list, at), level) in found {
            if at == 0 && level.headings == 0 {
                let all = level.paragraphs;
                let over = all > 1 && level.over * 2 > all;
                if level.sentences == 0 && level.strong == all && (level.named || over) {
                    self.levels.headings.push(list);
                }
            } else if at > 0 && level.headings > 0 && level.sentences * 5 > level.paragraphs * 3 {
                self.levels.clauses.entry(list).or_insert(at);
            }
        }
    }

    /// What a paragraph in a list is, where its style alone does not say.
    pub(super) fn role_in_list(&self, role: Role, list: Option<&(String, usize)>) -> Role {
        let Some((id, level)) = list else {
            return role;
        };
        let kind = self.numbering.kind(id);
        let clauses = self.levels.clauses.get(kind);
        match role {
            Role::Heading(_) if clauses.is_some_and(|from| level >= from) => Role::Body,
            Role::Body | Role::Own(_)
                if *level == 0 && self.levels.headings.iter().any(|h| h == kind) =>
            {
                Role::Heading(1)
            }
            other => other,
        }
    }

    /// Counts a numbered heading, which starts the lists under it again.
    pub(super) fn count_heading(&mut self, id: &str, level: usize) {
        self.count(id, level);
        let kind = self.numbering.kind(id).to_owned();
        for (other, counts) in &mut self.counts {
            if self.numbering.kind(other) == kind
                && let Some(below) = counts.get_mut(level + 1..)
            {
                below.fill(None);
            }
        }
        self.under = Some((kind, level));
    }

    /// Whether the headings in the list `id` count apart from the others, as
    /// "Schedule 1" does after the clauses of an agreement. Their numbers are
    /// words then, as Typst has one way to count headings.
    pub(super) fn is_schedule(&self, id: &str, at: usize, level: u8) -> bool {
        let kind = self.numbering.kind(id);
        if at > 0 || level > 1 {
            return self.schedules.as_deref() == Some(kind);
        }
        let others = (self.heads_in.as_ref())
            .is_some_and(|(main, _)| !main.is_empty() && self.numbering.kind(main) != kind);
        others && self.numbering.is_named(id)
    }

    /// Counts a heading of a schedule, and answers its number as Word shows
    /// it, with what stands between that and its words.
    pub(super) fn count_schedule(&mut self, id: &str, at: usize) -> Option<String> {
        self.count_heading(id, at);
        // The clauses under it have its number in words too.
        self.under = None;
        self.schedules = Some(self.numbering.kind(id).to_owned());
        let (text, _) = self.numbering.texts.get(id)?.get(at)?;
        let (levels, counts) = (self.numbering.lists.get(id)?, self.counts.get(id)?);
        let mut parts = text.split('%');
        let mut out = parts.next()?.to_owned();
        for part in parts {
            let level = part.chars().next()?.to_digit(10)?.checked_sub(1)? as usize;
            let (start, form) = levels.get(level)?.as_ref()?;
            out.push_str(&form.count(counts.get(level)?.unwrap_or(*start)));
            out.push_str(&part[1..]);
        }
        Some(out.trim().to_owned())
    }

    /// Whether an item counts under the number of the heading before it.
    pub(super) fn is_clause(&self, id: &str, level: usize) -> bool {
        self.counts_under(id, level)
            .zip(level.checked_sub(1))
            .is_some_and(|under| self.under.as_ref() == Some(&under))
    }
}
