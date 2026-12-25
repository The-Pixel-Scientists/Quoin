// SPDX-License-Identifier: AGPL-3.0-or-later
//! Capitals and small letters (issue #385): the selected words in capitals,
//! in small letters, or with a capital where a word or a sentence starts.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::reading::Cell;
use crate::{Document, EditError, Patch};

/// How the letters are to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Case {
    /// What comes after how they are now: small letters, then a capital
    /// where each word starts, or each sentence where there is a whole one,
    /// then capitals.
    Next,
    Upper,
    Lower,
    Words,
    Sentences,
}

impl Document {
    /// Changes the letters in `range`, however they are dressed, and says
    /// where they are then. `None` where there is nothing to change.
    pub fn change_case(
        &self,
        range: Range<usize>,
        case: Case,
    ) -> Result<Option<(Patch, Range<usize>)>, EditError> {
        if self.source().get(range.clone()).is_none() {
            return Err(EditError::OutOfBounds);
        }
        let mut runs: Vec<(bool, Vec<Cell>)> = Vec::new();
        for block in self.view() {
            let mut own = vec![Vec::new()];
            self.runs(&block.inlines, &mut own);
            for (n, run) in own.into_iter().enumerate() {
                let Some(first) = run.first() else {
                    continue;
                };
                // What follows a reference goes on with its sentence.
                let starts = n == 0 || self.source()[..first.range.start].ends_with('[');
                runs.push((starts, run));
            }
        }
        let within = |c: &Cell| range.start <= c.range.start && c.range.end <= range.end;
        let chosen = || runs.iter().flat_map(|(_, run)| run).filter(|c| within(c));
        let case = match case {
            Case::Next => next(chosen().map(|c| c.ch)),
            case => case,
        };
        let lang = self.doc_settings().lang;
        let turkish = lang.is_some_and(|l| l == "tr" || l == "az");
        let mut edits = Vec::new();
        for (starts, run) in &runs {
            let mut at = Place::new(*starts);
            for (n, cell) in run.iter().enumerate() {
                let next = run.get(n + 1).map(|c| c.ch);
                let capital = at.capital(cell.ch, next, case);
                at.pass(cell.ch);
                let Some(capital) = capital.filter(|_| within(cell)) else {
                    continue;
                };
                let ends = at.in_word && !next.is_some_and(char::is_alphabetic);
                let now = letter(cell.ch, capital, turkish, ends);
                if now != cell.ch {
                    edits.push((cell.range.clone(), now.to_string()));
                }
            }
        }
        if edits.is_empty() {
            return Ok(None);
        }
        let shift = |(r, t): &(Range<usize>, String)| t.len() as isize - r.len() as isize;
        let longer: isize = edits.iter().map(shift).sum();
        let end = range.end.saturating_add_signed(longer);
        Ok(Some((self.combine(edits), range.start..end)))
    }
}

/// What the letters are to be after how they are now.
fn next(letters: impl Iterator<Item = char> + Clone) -> Case {
    let mut cased = letters
        .clone()
        .filter(|c| c.is_uppercase() || c.is_lowercase());
    if cased.clone().all(char::is_uppercase) {
        Case::Lower
    } else if !cased.all(char::is_lowercase) {
        Case::Upper
    } else if letters.clone().any(|c| matches!(c, '.' | '!' | '?')) {
        Case::Sentences
    } else {
        Case::Words
    }
}

/// Where in a word and a sentence the next letter is.
struct Place {
    in_word: bool,
    /// No letter of the sentence has been yet.
    starts: bool,
    /// The last sign ended a sentence, if a space follows.
    ended: bool,
}

impl Place {
    fn new(starts: bool) -> Self {
        Self {
            in_word: false,
            starts,
            ended: false,
        }
    }

    /// Whether `c`, which comes here before `next`, is to be a capital.
    /// `None` leaves it as it is.
    fn capital(&self, c: char, next: Option<char>, case: Case) -> Option<bool> {
        let first = !self.in_word;
        match case {
            Case::Upper => Some(true),
            Case::Lower | Case::Next => Some(false),
            Case::Words => Some(first),
            // The English word for oneself.
            Case::Sentences if c == 'I' && first && !next.is_some_and(char::is_alphanumeric) => {
                None
            }
            Case::Sentences => Some(first && self.starts),
        }
    }

    fn pass(&mut self, c: char) {
        let closes = matches!(c, ')' | ']' | '"' | '”' | '’' | '\'' | '»');
        if c.is_alphanumeric() {
            self.in_word = true;
            self.starts = false;
        } else if !matches!(c, '’' | '\'') {
            // An apostrophe is inside a word.
            self.in_word = false;
        }
        self.starts |= self.ended && c.is_whitespace();
        self.ended = matches!(c, '.' | '!' | '?' | '…') || self.ended && closes;
    }
}

/// `c` as a capital or a small letter. One that would become two letters,
/// such as ß, stays, as there would be no way back.
fn letter(c: char, capital: bool, turkish: bool, ends: bool) -> char {
    match (c, capital) {
        ('i', true) if turkish => 'İ',
        ('I', false) if turkish => 'ı',
        ('İ', false) => 'i',
        // Greek writes the last letter of a word in a way of its own.
        ('Σ', false) if ends => 'ς',
        (_, true) => only(c.to_uppercase()).unwrap_or(c),
        (_, false) => only(c.to_lowercase()).unwrap_or(c),
    }
}

fn only(mut all: impl Iterator<Item = char>) -> Option<char> {
    all.next().filter(|_| all.next().is_none())
}
