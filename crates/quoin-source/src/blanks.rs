// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines to write an answer on, in a form or a questionnaire (issue #423).
//! Each goes on to the side of the page, wherever the words before it end.
//! And words at the right of a line whose first words are at the left (#424),
//! with dots up to them, as before the prices of a menu (#485).

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::ticks::BOXES;
use crate::{Document, EditError, Patch, nothing_but_a_marker};

/// One of them, among words.
pub const BLANK: &str = "box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))";
/// An empty box among words, as wide as the page's writing and `cm` high, to
/// draw or write in (issue #483).
pub fn empty_box(cm: f64) -> String {
    let cm = (cm * 100.0).round() / 100.0;
    format!("box(width: 1fr, height: {cm}cm, stroke: 0.5pt)")
}
/// How high one can be, in centimetres.
pub const BOX_HIGH: std::ops::RangeInclusive<f64> = 0.5..=25.0;
/// Puts what follows it at the right of the line, among words.
pub const TO_RIGHT: &str = "h(1fr)";
/// The same, with dots in between.
pub const DOTS: &str = "box(width: 1fr, repeat(gap: 0.2em)[.])";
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

    /// Patch to put an empty box `cm` high under the words at `at`, and where
    /// the writing goes on.
    pub fn insert_empty_box(&self, at: usize, cm: f64) -> Result<(Patch, usize), EditError> {
        if !BOX_HIGH.contains(&cm) {
            return Err(EditError::OutOfBounds);
        }
        self.insert_among(at, &empty_box(cm), true)
    }

    /// Whether the words that end at `at` are lines to write on or an empty
    /// box, with nothing else on the last line. What is typed next goes under
    /// them (issue #484). One line alone may be a gap in a sentence.
    pub fn ends_in_blanks(&self, at: usize) -> bool {
        let s = self.source();
        let Some(before) = s.get(..at) else {
            return false;
        };
        let Some(start) = before.rfind("#box(width: 1fr, height: ") else {
            return false;
        };
        let code = &before[start + 1..];
        let is_box = code
            .strip_prefix("box(width: 1fr, height: ")
            .and_then(|c| c.strip_suffix("cm, stroke: 0.5pt)"))
            .is_some_and(|cm| cm.parse::<f64>().is_ok());
        let above = before[..start].trim_end_matches(' ');
        let line = above.rfind('\n').map_or(0, |i| i + 1);
        let under = above.ends_with('\\');
        let alone = above.ends_with(['\n', '[']) || above.is_empty() || {
            nothing_but_a_marker(&format!("{} ", &above[line..]))
        };
        (is_box && (under || alone))
            || (code == BLANK && under && above[..above.len() - 1].trim_end().ends_with(BLANK))
    }

    /// Patch to put what is after `at` in its line at the right, and where the
    /// writing goes on.
    pub fn insert_to_right(&self, at: usize) -> Result<(Patch, usize), EditError> {
        self.insert_among(at, TO_RIGHT, false)
    }

    /// Patch to put what is after `at` in its line at the right with dots up
    /// to it, and where the writing goes on.
    pub fn insert_dots(&self, at: usize) -> Result<(Patch, usize), EditError> {
        let (mut patch, caret) = self.insert_among(at, DOTS, false)?;
        let (from, end) = (patch.range.start, patch.text.len());
        // Unlike an empty space, they would touch the words.
        if caret == from + end && !self.source()[patch.range.end..].starts_with(' ') {
            patch.text.push(' ');
        }
        Ok((patch, caret + 1))
    }

    /// Patch to put dots in the empty space of the lines in `range`, where
    /// something is at the right of them, and where the words in `range` are
    /// then. Where all of them have dots, it takes those away. `None` where
    /// nothing is at the right.
    pub fn turn_dots(&self, range: Range<usize>) -> Option<(Patch, Range<usize>)> {
        let s = self.source();
        let (before, after) = (s.get(..range.start)?, s.get(range.end..)?);
        // A line ends at its last letter or at a `\` with a space after it.
        let ends = |i: &usize| s[*i..].starts_with('\n') || s[*i..].starts_with("\\ ");
        let start = (before.rmatch_indices(['\n', '\\']).map(|m| m.0)).find(ends);
        let start = start.map_or(0, |i| i + 1);
        let end = (after.match_indices(['\n', '\\']).map(|m| range.end + m.0)).find(ends);
        let end = end.unwrap_or(s.len());
        let mut found = Vec::new();
        gaps_in(
            &LinkedNode::new(self.src.root()),
            s,
            &(start..end),
            &mut found,
        );
        let (first, last) = (found.first()?.0.start, found.last()?.0.end);
        let dots = found.iter().any(|(_, has)| !has);
        let mut text = String::new();
        let mut at = first;
        let mut now = range.clone();
        for (gap, _) in found {
            text.push_str(&s[at..gap.start]);
            text.push_str(if dots { DOTS } else { TO_RIGHT });
            at = gap.end;
            if dots && !s[at..].starts_with([' ', '\n', ']']) {
                text.push(' ');
            }
            for (was, now) in [(range.start, &mut now.start), (range.end, &mut now.end)] {
                if was >= gap.end {
                    *now = first + text.len() + (was - gap.end);
                }
            }
        }
        let patch = Patch {
            range: first..last,
            text,
        };
        Some((patch, now))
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

/// Whether `call` fills up its line with dots, written as Quoin does or in one
/// of the ways that people do by hand.
pub fn is_dots(call: &str) -> bool {
    let call: String = call.chars().filter(|c| !c.is_whitespace()).collect();
    let body = call
        .strip_prefix("box(width:1fr,repeat")
        .and_then(|rest| rest.strip_suffix("[.])"));
    body.is_some_and(|given| {
        given.is_empty() || given.starts_with('(') && given.find(')') == Some(given.len() - 1)
    })
}

/// The gaps in `range` that have what follows at the right of its line, and
/// whether each has dots.
fn gaps_in(
    node: &LinkedNode,
    source: &str,
    range: &Range<usize>,
    out: &mut Vec<(Range<usize>, bool)>,
) {
    let at = node.range();
    // A header or a style has a look of its own.
    let sets = matches!(
        node.kind(),
        SyntaxKind::SetRule | SyntaxKind::ShowRule | SyntaxKind::LetBinding
    );
    if sets || at.end <= range.start || at.start >= range.end {
        return;
    }
    if node.kind() == SyntaxKind::FuncCall {
        let call = &source[at.clone()];
        let dots = is_dots(call);
        if dots || call == TO_RIGHT {
            if range.start <= at.start && at.end <= range.end {
                out.push((at, dots));
            }
            return;
        }
    }
    node.children()
        .for_each(|c| gaps_in(&c, source, range, out));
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
    fn an_empty_box_goes_under_the_words() {
        let put = |text: &str| {
            let at = text.find('|').unwrap();
            let d = Document::open(text.replacen('|', "", 1), Config::default());
            let (patch, _) = d.insert_empty_box(at, 4.0).unwrap();
            let mut out = d.source().to_owned();
            out.replace_range(patch.range, &patch.text);
            out.replace("#box(width: 1fr, height: 4cm, stroke: 0.5pt)", "[]")
        };
        assert_eq!(put("+ Draw it:|\n"), "+ Draw it: \\ []\n");
        assert_eq!(put("One.\n\n|\n"), "One.\n\n[]\n");
        let d = Document::open("One.", Config::default());
        assert!(d.insert_empty_box(4, 0.0).is_err());
        assert!(d.insert_empty_box(4, f64::NAN).is_err());
    }

    #[test]
    fn typing_goes_on_under_them() {
        let ends = |text: &str| {
            let text = text
                .replace('_', &format!("#{BLANK}"))
                .replace("[]", &format!("#{}", empty_box(4.0)));
            Document::open(&text, Config::default()).ends_in_blanks(text.len())
        };
        assert!(ends("+ Why? \\ _ \\ _"));
        assert!(ends("_ \\ _"));
        assert!(ends("+ Draw it: \\ []"));
        assert!(ends("One.\n\n[]") && ends("+ []"));
        // A gap in a sentence, a form with a line for each, and words after.
        for text in [
            "_",
            "Name: _",
            "Name: _ \\ Class: _",
            "Why? \\ _",
            "_ \\ _ or",
        ] {
            assert!(!ends(text), "{text}");
        }
    }

    #[test]
    fn dots_keep_a_space_on_both_sides() {
        let put = |text: &str| {
            let at = text.find('|').unwrap();
            let mut d = Document::open(text.replacen('|', "", 1), Config::default());
            let (patch, caret) = d.insert_dots(at).unwrap();
            d.apply(&patch).unwrap();
            let mut out = d.source().to_owned();
            out.insert(caret, '^');
            out.replace(&format!("#{DOTS}"), "_")
        };
        assert_eq!(put("Soup|\n"), "Soup _ ^\n");
        assert_eq!(put("Soup |£5\n"), "Soup _ ^£5\n");
        assert_eq!(put("Soup| £5\n"), "Soup _ ^£5\n");
        assert_eq!(put("#table([Soup|], [])\n"), "#table([Soup _ ^], [])\n");
        assert_eq!(put("One.\n\n|\n"), "One.\n\n_ ^\n");
    }

    #[test]
    fn dots_go_in_the_lines_that_have_something_at_the_right() {
        let turn = |text: &str, words: &str| {
            let from = text.find(words).unwrap();
            let d = Document::open(text, Config::default());
            let (patch, now) = d.turn_dots(from..from + words.len())?;
            let mut out = text.to_owned();
            out.replace_range(patch.range, &patch.text);
            // The same words are selected, whatever is in the gaps in them.
            let ends = |s: &str| (s.chars().next(), s.chars().last());
            assert_eq!(ends(&out[now]), ends(words));
            Some(out)
        };
        let menu = "Soup #h(1fr) £5\n\nFish #h(1fr) £9 \\ Pie #h(1fr) £8\n\n`#h(1fr)` Tea\n";
        let one = menu.replacen("h(1fr)", DOTS, 1);
        assert_eq!(turn(menu, "Soup").as_ref(), Some(&one));
        assert_eq!(turn(&one, "£5").as_deref(), Some(menu));
        // What is in code is words.
        let all = menu.replacen("h(1fr)", DOTS, 3);
        assert_eq!(turn(&one, one.trim_end()).as_ref(), Some(&all));
        assert_eq!(turn(&all, all.trim_end()).as_deref(), Some(menu));
        let pie = menu.replacen("Pie #h(1fr)", &format!("Pie #{DOTS}"), 1);
        assert_eq!(turn(menu, "Pie").as_ref(), Some(&pie));
        assert_eq!(turn(menu, "Tea"), None);
        let apart = format!("Soup #{DOTS} £5");
        assert_eq!(turn("Soup #h(1fr)£5", "Soup #h(1fr)£5"), Some(apart));
        assert!(turn("Fish \\& pie #h(1fr) \\$5", "Fish").is_some());
        assert!(turn("Fish \\& pie #h(1fr) \\$5", "5").is_some());
        assert!(is_dots("box(width: 1fr, repeat[.])"));
        assert!(!is_dots("box(width: 1fr, repeat[-])"));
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
