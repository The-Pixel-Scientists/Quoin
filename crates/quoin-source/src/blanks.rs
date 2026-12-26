// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines to write an answer on, in a form or a questionnaire (issue #423).
//! Each goes on to the side of the page, wherever the words before it end.
//! And words at the right of a line whose first words are at the left (#424).

use crate::ticks::BOXES;
use crate::{Document, EditError, Patch, nothing_but_a_marker};

/// One of them, among words.
pub const BLANK: &str = "box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))";
/// Puts what follows it at the right of the line, among words.
pub const TO_RIGHT: &str = "h(1fr)";
/// The most that go in at once.
pub const MOST_BLANKS: usize = 30;

impl Document {
    /// Patch to put `lines` to write on at `at`, and where the writing goes
    /// on. One is on the line there, after its words. More are under it.
    pub fn insert_blanks(&self, at: usize, lines: usize) -> Result<(Patch, usize), EditError> {
        if !(1..=MOST_BLANKS).contains(&lines) {
            return Err(EditError::OutOfBounds);
        }
        let more = format!(" \\ #{BLANK}").repeat(lines - 1);
        self.insert_among(at, &format!("{BLANK}{more}"), lines > 1)
    }

    /// Patch to put what is after `at` in its line at the right, and where the
    /// writing goes on.
    pub fn insert_to_right(&self, at: usize) -> Result<(Patch, usize), EditError> {
        self.insert_among(at, TO_RIGHT, false)
    }

    /// Patch to put `code` among words, with spaces to keep it apart from
    /// them, or `under` them.
    fn insert_among(
        &self,
        at: usize,
        code: &str,
        under: bool,
    ) -> Result<(Patch, usize), EditError> {
        let mut patch = self.insert_code(at, code)?;
        // In an empty line there are no words to keep them apart from.
        if patch.range.is_empty() && patch.text.starts_with('#') {
            let s = self.source();
            let line = s[..at].rfind('\n').map_or(0, |i| i + 1);
            let end = s[at..].find('\n').map_or(s.len(), |i| at + i);
            let (before, after) = (&s[line..at], &s[at..end]);
            let words = before.trim_end().trim_end_matches(BOXES).trim_end();
            let first = words.ends_with(['[', '\\']) || nothing_but_a_marker(&format!("{words} "));
            if under && !first {
                patch.text.insert_str(0, "\\ ");
            }
            if !(before.is_empty() || before.ends_with([' ', '['])) {
                patch.text.insert(0, ' ');
            }
            // What follows goes on after them.
            if !after.trim_start().is_empty() && !after.trim_start().starts_with([']', '\\']) {
                patch.text.push_str(if under { " \\" } else { "" });
                if !after.starts_with(' ') {
                    patch.text.push(' ');
                }
            }
        }
        let last = patch.text.rfind(code).ok_or(EditError::BreaksSyntax)?;
        let caret = patch.range.start + last + code.len();
        Ok((patch, caret))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    /// `text` with `lines` put in at the `|`, and a `|` where the writing
    /// goes on. Each line is `_` here.
    fn put(text: &str, lines: usize) -> String {
        let at = text.find('|').unwrap();
        let mut d = Document::open(text.replacen('|', "", 1), Config::default());
        let (patch, caret) = d.insert_blanks(at, lines).unwrap();
        d.apply(&patch).unwrap();
        let mut out = d.source().to_owned();
        out.insert(caret, '|');
        out.replace(&format!("#{BLANK}"), "_")
    }

    #[test]
    fn lines_go_after_the_words_or_under_them() {
        assert_eq!(put("Name:|\n", 1), "Name: _|\n");
        assert_eq!(put("Name: | Date:\n", 1), "Name: _| Date:\n");
        assert_eq!(put("Name:|Date:\n", 1), "Name: _| Date:\n");
        assert_eq!(put("+ Why?|\n+ How?\n", 2), "+ Why? \\ _ \\ _|\n+ How?\n");
        assert_eq!(put("+ Why? |Say.\n", 2), "+ Why? \\ _ \\ _| \\ Say.\n");
        assert_eq!(put("One.\n\n|\n\nTwo.\n", 2), "One.\n\n_ \\ _|\n\nTwo.\n");
        assert_eq!(put("One.\n\n+ |\n", 2), "One.\n\n+ _ \\ _|\n");
        assert_eq!(put("- ☐ |\n", 2), "- ☐ _ \\ _|\n");
        assert_eq!(
            put("#table([Other:|], [])\n", 1),
            "#table([Other: _|], [])\n"
        );
        assert_eq!(put("#table([|], [])\n", 2), "#table([_ \\ _|], [])\n");
    }

    #[test]
    fn what_follows_goes_to_the_right() {
        let put = |text: &str| {
            let at = text.find('|').unwrap();
            let mut d = Document::open(text.replacen('|', "", 1), Config::default());
            let (patch, caret) = d.insert_to_right(at).unwrap();
            d.apply(&patch).unwrap();
            let mut out = d.source().to_owned();
            out.insert(caret, '|');
            out
        };
        assert_eq!(put("Master| 2019\n"), "Master #h(1fr)| 2019\n");
        assert_eq!(put("Master |2019\n"), "Master #h(1fr)| 2019\n");
        assert_eq!(put("+ Why?|\n"), "+ Why? #h(1fr)|\n");
        assert_eq!(put("|2019\n"), "#h(1fr)| 2019\n");
    }

    #[test]
    fn there_are_a_few_at_a_time() {
        let d = Document::open("One.", Config::default());
        assert!(d.insert_blanks(4, 0).is_err());
        assert!(d.insert_blanks(4, MOST_BLANKS + 1).is_err());
    }
}
