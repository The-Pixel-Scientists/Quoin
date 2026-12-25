// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Pandoc and Quarto say of a thing in curly brackets after it:
//! `{#fig-quay .wide width=50% fig-alt="A quay"}`.

use crate::model::{Inline, Width};

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Attributes {
    pub(super) id: Option<String>,
    pub(super) classes: Vec<String>,
    pub(super) pairs: Vec<(String, String)>,
}

impl Attributes {
    /// Those `text` starts with, and how much of it they take up.
    pub(super) fn read(text: &str) -> Option<(Self, usize)> {
        let mut out = Self::default();
        let mut word = String::new();
        let mut quoted = false;
        let mut words = Vec::new();
        for (at, c) in text.char_indices().skip(1) {
            match c {
                // Curly ones too, which stand for them in text.
                '"' | '“' | '”' => quoted = !quoted,
                '\n' if quoted => word.push(' '),
                '}' if !quoted => {
                    words.push(word);
                    words.retain(|w| !w.is_empty());
                    for w in words {
                        out.add(&w)?;
                    }
                    return text.starts_with('{').then_some((out, at + 1));
                }
                '{' if !quoted => return None,
                c if c.is_whitespace() && !quoted => words.push(std::mem::take(&mut word)),
                c => word.push(c),
            }
        }
        None
    }

    fn add(&mut self, word: &str) -> Option<()> {
        if let Some(id) = word.strip_prefix('#') {
            self.id = Some(id.to_string()).filter(|i| !i.is_empty());
        } else if let Some(class) = word.strip_prefix('.') {
            self.classes.push(class.to_ascii_lowercase());
        } else if let Some((key, value)) = word.split_once('=') {
            self.pairs.push((key.to_ascii_lowercase(), value.into()));
        } else {
            // Anything else is not one of these.
            return (word == "-").then(|| self.classes.push("unnumbered".into()));
        }
        Some(())
    }

    /// Those after the three or more colons that open a block, where a
    /// class may stand alone.
    pub(super) fn of_block(text: &str) -> Self {
        let text = text.trim().trim_end_matches(':').trim_end();
        match Self::read(text) {
            Some((read, _)) => read,
            None => Self {
                classes: vec![text.trim_matches(['{', '}', '.']).to_ascii_lowercase()],
                ..Default::default()
            },
        }
    }

    /// Takes those at the end of `runs` off them.
    pub(super) fn off_the_end(runs: &mut Vec<Inline>) -> Self {
        let Some(Inline::Text(t)) = runs.last_mut() else {
            return Self::default();
        };
        let trimmed = t.trim_end();
        let Some(at) = trimmed.rfind('{') else {
            return Self::default();
        };
        match Self::read(&trimmed[at..]) {
            Some((read, length)) if at + length == trimmed.len() => {
                let kept = trimmed[..at].trim_end().len();
                t.truncate(kept);
                if t.is_empty() {
                    runs.pop();
                }
                read
            }
            _ => Self::default(),
        }
    }

    pub(super) fn has(&self, class: &str) -> bool {
        self.classes.iter().any(|c| c == class)
    }

    pub(super) fn get(&self, key: &str) -> Option<&str> {
        let pair = self.pairs.iter().find(|(k, _)| k == key)?;
        Some(&pair.1)
    }

    pub(super) fn width(&self) -> Option<Width> {
        let said = self.get("width").or_else(|| self.get("out-width"))?;
        width(said)
    }
}

/// A width such as `50%`, `6cm` or `300px`.
pub(super) fn width(said: &str) -> Option<Width> {
    let end = said
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(said.len());
    let number: f64 = said[..end].parse().ok()?;
    let width = match said[end..].trim() {
        "%" => Width::Percent(number.min(100.0)),
        "cm" => Width::Cm(number),
        "mm" => Width::Cm(number / 10.0),
        "in" => Width::Cm(number * 2.54),
        "" | "px" => Width::Cm(number / 96.0 * 2.54),
        _ => return None,
    };
    let fits = matches!(width, Width::Percent(n) | Width::Cm(n) if n > 0.5 && n <= 100.0);
    fits.then_some(width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_classes_and_the_rest() {
        let (a, length) =
            Attributes::read("{#fig-a .wide width=50% fig-alt=\"A {b}\"} on").unwrap();
        assert_eq!(length, 40);
        assert_eq!(a.id.as_deref(), Some("fig-a"));
        assert!(a.has("wide"));
        assert_eq!(a.get("fig-alt"), Some("A {b}"));
        assert_eq!(a.width(), Some(Width::Percent(50.0)));
        for not in ["{not these}", "{#open", "(#a)", "{{#a}}", ""] {
            assert_eq!(Attributes::read(not), None, "{not}");
        }
        assert!(Attributes::read("{-}").unwrap().0.has("unnumbered"));
        assert!(Attributes::of_block(" callout-tip :::").has("callout-tip"));
    }

    #[test]
    fn widths() {
        assert_eq!(width("96px"), Some(Width::Cm(2.54)));
        assert_eq!(width("30mm"), Some(Width::Cm(3.0)));
        assert_eq!(width("auto"), None);
        assert_eq!(width("0"), None);
    }
}
