// SPDX-License-Identifier: AGPL-3.0-or-later
//! A paragraph as words, with what stands between them.

use crate::Finding;

pub(crate) struct Word {
    /// In small letters, with plain apostrophes.
    pub small: String,
    /// As it is written.
    pub written: String,
    /// Where it is, in UTF-16 units.
    from: usize,
    to: usize,
    /// What stands between the word before and this one.
    gap: String,
}

pub(crate) struct Text {
    pub words: Vec<Word>,
    /// What stands after the last word.
    end: String,
    /// The paragraph's own apostrophe.
    curly: bool,
}

impl Text {
    pub fn new(text: &str) -> Self {
        let letters: Vec<char> = text.chars().collect();
        let is = |n: usize, what: fn(char) -> bool| letters.get(n).is_some_and(|c| what(*c));
        let mut words = Vec::new();
        let (mut n, mut unit) = (0, 0);
        let mut gap = String::new();
        while n < letters.len() {
            if !letters[n].is_alphanumeric() {
                gap.push(letters[n]);
                unit += letters[n].len_utf16();
                n += 1;
                continue;
            }
            let start = n;
            while is(n, char::is_alphanumeric)
                || is(n, |c| "'’-\u{2011}".contains(c)) && is(n + 1, char::is_alphanumeric)
                // 1,200 and 2.5 are one word each.
                || is(n, |c| ".,".contains(c))
                    && is(n - 1, |c| c.is_ascii_digit())
                    && is(n + 1, |c| c.is_ascii_digit())
            {
                n += 1;
            }
            let written: String = letters[start..n].iter().collect();
            let to = unit + written.encode_utf16().count();
            words.push(Word {
                small: written.to_lowercase().replace('’', "'"),
                written,
                from: unit,
                to,
                gap: std::mem::take(&mut gap),
            });
            unit = to;
        }
        Self {
            words,
            end: gap,
            curly: text.contains('’'),
        }
    }

    /// The word at `n` in small letters, or nothing past either end.
    pub fn small(&self, n: usize) -> &str {
        self.words.get(n).map_or("", |w| &w.small)
    }

    /// What stands before the word at `n`.
    pub fn gap(&self, n: usize) -> &str {
        &self.words[n].gap
    }

    /// What stands after the word at `n`.
    pub fn after(&self, n: usize) -> &str {
        self.words.get(n + 1).map_or(&self.end, |w| &w.gap)
    }

    /// The word after `n` with only a space between, or nothing.
    pub fn next(&self, n: usize) -> &str {
        match self.words.get(n + 1) {
            Some(word) if is_space(&word.gap) => &word.small,
            _ => "",
        }
    }

    /// The word before `n` with only a space between, or nothing.
    pub fn before(&self, n: usize) -> &str {
        match n.checked_sub(1) {
            Some(last) if is_space(&self.words[n].gap) => &self.words[last].small,
            _ => "",
        }
    }

    /// Whether the words from `n` are `these`, with only spaces between.
    pub fn are(&self, n: usize, these: &[&str]) -> bool {
        these.iter().enumerate().all(|(i, word)| match i {
            0 => self.small(n) == *word,
            _ => self.next(n + i - 1) == *word,
        })
    }

    /// Whether a sentence starts with the word at `n`.
    pub fn starts(&self, n: usize) -> bool {
        let gap = &self.words[n].gap;
        n == 0 || gap.contains(['.', '!', '?', ':', '\n', '•'])
    }

    /// Whether a sentence, or a part of one, ends with the word at `n`.
    pub fn ends(&self, n: usize) -> bool {
        let gap = self.after(n);
        gap.starts_with(['.', '!', '?', ',', ';', ':'])
            || n + 1 == self.words.len() && gap.trim().is_empty()
    }

    /// Whether `one` of these comes before `n` in its sentence.
    pub fn earlier(&self, n: usize, these: &[&str]) -> bool {
        let mut at = n;
        while !self.starts(at) {
            at -= 1;
            if these.contains(&self.small(at)) {
                return true;
            }
        }
        false
    }

    /// Something to say of the words from `from` to `to`, both in it. What
    /// could be there gets the capital and the apostrophe of what is.
    pub fn say(
        &self,
        rule: &str,
        from: usize,
        to: usize,
        why: String,
        instead: &[String],
    ) -> Finding {
        let capital = self.words[from].written.starts_with(char::is_uppercase)
            && (self.starts(from) || self.words[from].small == "i");
        let like = |words: &String| {
            let words = match self.curly {
                true => words.replace('\'', "’"),
                false => words.clone(),
            };
            let mut letters = words.chars();
            match letters.next() {
                Some(first) if capital => first.to_uppercase().chain(letters).collect(),
                _ => words,
            }
        };
        Finding {
            from: self.words[from].from,
            to: self.words[to].to,
            why,
            instead: instead.iter().map(like).collect(),
            rule: rule.to_owned(),
        }
    }
}

fn is_space(gap: &str) -> bool {
    !gap.is_empty() && gap.chars().all(|c| c.is_whitespace() && c != '\n')
}
