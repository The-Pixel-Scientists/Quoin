// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tabs between words, for a programme or a list of names (issue #437). One
//! is `\u{9}` in the document, and a rule there has what follows start at the
//! next stop.

use crate::{Config, Document, EditError, Patch};

/// A tab among words, as Typst.
pub const TAB: &str = "\\u{9}";

/// Typst has no stops. So in a paragraph the words before each tab get a box
/// as wide as the stops they take up, which are 1.27 cm apart as in Word.
/// Words that take up more than a few may go on to another line, which a box
/// does not. Where the other lines of a paragraph hang, the first stop is where
/// they start, as in a list of terms (issue #553). Everywhere else a tab is a
/// space of one stop.
const TABS: &str = "#show \"\\t\": h(1.27cm)\n#show par: it => { let tab(c) = c.fields().at(\"child\", default: c) == h(1.27cm); let all = it.body.fields().at(\"children\", default: (it.body,)); if not all.any(tab) { return it }; let (out, words) = ((), ()); for c in all { if tab(c) { let held = words.join(); let first = out == (); out.push(context { let w = measure(held).width; let hang = it.hanging-indent.to-absolute(); if first and w + 3pt < hang { box(width: hang, held) } else if w > 8cm { held + h(1.27cm) } else { box(width: calc.ceil((w + 3pt) / 1.27cm) * 1.27cm, held) } }); words = () } else if c.func() == linebreak { out += words + (c,); words = () } else { words.push(c) } }; par((out + words).join()) }\n";

/// How the second line of it starts, whichever version of Quoin wrote it.
const RULE: &str = "#show par: it => { let tab(c) = ";

/// `text` with the rule that lines up what follows a tab, where it has any.
pub fn with_tabs(text: String) -> String {
    if !text.contains(TAB) {
        return text;
    }
    let mut document = Document::open(text, Config::default());
    if let Some(patch) = document.ready_tabs() {
        // It only adds lines to the settings, so it always fits.
        let _ = document.apply_locked(&patch);
    }
    document.source().to_string()
}

impl Document {
    /// How many tabs there are among the words.
    pub fn tabs(&self) -> usize {
        self.source().matches(TAB).count()
    }

    /// Patch that has the pages line up what follows a tab, or nothing where
    /// there are none or the document says so already.
    pub fn ready_tabs(&self) -> Option<Patch> {
        let s = self.source();
        if self.tabs() == 0 || s.contains(TABS.trim_end()) {
            return None;
        }
        // One from before takes the place of it.
        if let Some(from) = s.find(RULE) {
            let long = s[from..].find('\n').unwrap_or(s.len() - from);
            let rule = TABS.trim_end().split_once('\n').map_or("", |(_, r)| r);
            return Some(Patch {
                range: from..from + long,
                text: rule.to_string(),
            });
        }
        Some(self.settings_patch(TABS.to_string()))
    }

    /// Patch to put a tab at `at`, and where the writing goes on. Spaces
    /// there go, as the words after them would start further in than others.
    pub fn insert_tab(&self, at: usize) -> Result<(Patch, usize), EditError> {
        let mut patch = self.insert_in_line(at, |_, _| Ok(TAB.into()))?;
        if patch.range.is_empty() && patch.text == TAB {
            let s = self.source();
            let words = s[..at].trim_end_matches(' ');
            // A line can start with one, and `\\ ` ends the line before.
            if !words.ends_with(['\n', '\\', '[']) && !words.is_empty() {
                patch.range.start = words.len();
            }
            patch.range.end = s.len() - s[at..].trim_start_matches(' ').len();
        }
        let caret = patch.text.find(TAB).ok_or(EditError::BreaksSyntax)?;
        let caret = patch.range.start + caret + TAB.len();
        Ok((patch, caret))
    }
}
