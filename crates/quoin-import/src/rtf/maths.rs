// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equations. Each part is a group that begins with Word's own name for it
//! and an `m` before that: `{\mf{\mnum{\mr a}}{\mden{\mr b}}}`.

use super::{Began, Reader, To};
use crate::odt::write::escaped;

/// A part of an equation.
#[derive(Debug, Default)]
pub(super) struct Element {
    name: String,
    pub(super) text: String,
    inside: String,
}

impl Element {
    fn written(&self) -> String {
        let Self { name, text, inside } = self;
        match name.as_str() {
            "" => inside.clone(),
            "r" => format!(
                "<m:r>{inside}<m:t xml:space=\"preserve\">{}</m:t></m:r>",
                escaped(text)
            ),
            // One that says how the part it is in looks.
            _ if inside.is_empty() && !text.is_empty() => {
                format!("<m:{name} m:val=\"{}\"/>", escaped(text.trim()))
            }
            _ => format!("<m:{name}>{inside}</m:{name}>"),
        }
    }
}

impl Reader {
    /// A command in an equation. Only the first of a group names a part.
    pub(super) fn part_of_equation(&mut self, name: &str, first: bool, star: bool) {
        let part = name.strip_prefix('m').filter(|_| first);
        match part {
            Some("ctrlPr" | "mathPict") => self.state().to = To::Nothing,
            Some(part) => {
                self.maths.push(Element {
                    name: part.to_owned(),
                    ..Element::default()
                });
                self.frame().began = Some(Began::Element);
            }
            None if star => self.state().to = To::Nothing,
            None => {}
        }
    }

    pub(super) fn end_element(&mut self) {
        if self.maths.len() > 1
            && let Some(element) = self.maths.pop()
            && let Some(around) = self.maths.last_mut()
        {
            around.inside.push_str(&element.written());
        }
    }

    pub(super) fn end_equation(&mut self) {
        let whole = self.maths.drain(..).next();
        if let Some(whole) = whole.filter(|w| !w.inside.is_empty()) {
            self.beside(whole.written());
        }
    }
}
