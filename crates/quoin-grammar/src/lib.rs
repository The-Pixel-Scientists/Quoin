// SPDX-License-Identifier: AGPL-3.0-or-later
//! Common slips of grammar, found on this computer (issue #288).
//!
//! These are plain rules over the words of one paragraph. They know no
//! grammar beyond a few lists, so each speaks only where it is nearly always
//! right: a person who is told of ten things that are fine stops looking.
//! `tests/good.txt` holds sentences that must stay unmarked, and
//! `tests/slips.txt` ones that must not.

mod rules;
mod words;

use serde::{Deserialize, Serialize};

use words::Text;

/// Which English the writing is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum English {
    #[serde(rename = "en-GB")]
    British,
    #[serde(rename = "en-US")]
    American,
}

/// Something to look at again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Where it is, in UTF-16 units from the start of the paragraph.
    pub from: usize,
    pub to: usize,
    /// What is wrong with it, for the person.
    pub why: String,
    /// What could be there instead.
    pub instead: Vec<String>,
    /// The rule that found it, for one that is ignored.
    pub rule: String,
}

/// Stands for something in a paragraph that is not words, such as a citation.
pub const THING: char = '\u{fffc}';

/// What to look at again in `paragraph`.
pub fn check(english: English, paragraph: &str) -> Vec<Finding> {
    let text = Text::new(paragraph);
    let mut found = Vec::new();
    for at in 0..text.words.len() {
        rules::at(&text, at, english, &mut found);
    }
    // One thing is said of each place: what was found first there.
    let mut out: Vec<Finding> = Vec::new();
    for one in found {
        if !out.iter().any(|f| one.from < f.to && f.from < one.to) {
            out.push(one);
        }
    }
    out.sort_by_key(|f| f.from);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is found in `text`, and the first thing offered.
    fn found(text: &str) -> Vec<(String, String)> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let words = |f: &Finding| String::from_utf16(&units[f.from..f.to]).unwrap();
        let all = check(English::British, text);
        all.iter()
            .map(|f| (words(f), f.instead[0].clone()))
            .collect()
    }

    /// Each line has one slip, as `[what it says > what it should say]`.
    #[test]
    fn slips_are_found() {
        for line in include_str!("../tests/slips.txt").lines() {
            let (before, rest) = line.split_once('[').unwrap();
            let (slip, after) = rest.split_once(']').unwrap();
            let (wrong, right) = slip.split_once(" > ").unwrap();
            let text = format!("{before}{wrong}{after}");
            assert_eq!(
                found(&text),
                [(wrong.to_owned(), right.to_owned())],
                "{text}"
            );
        }
    }

    #[test]
    fn good_writing_is_left_alone() {
        for text in include_str!("../tests/good.txt").lines() {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn it_answers_in_the_writers_own_way() {
        // The first letter is two units long on the page.
        assert_eq!(found("🙂 They was late.")[0].0, "was");
        assert_eq!(
            found("“Its a good day,” said the clerk’s son.")[0].1,
            "It’s"
        );
        // A citation stands between words, and nothing is said across it.
        assert_eq!(found("He saw the \u{fffc} the clerk told him of."), []);
        let american = check(English::American, "The license was granted.");
        assert_eq!(american, []);
    }
}
