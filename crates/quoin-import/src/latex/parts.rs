// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts of a float that holds several pictures or tables side by side
//! (issue #370): `minipage`, `subfigure`, `\subfloat` and the like.

use super::source::Input;

/// One of them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Part {
    /// What is in it, its caption as a `\caption` too.
    pub inside: String,
    /// Its share of the text's width, where it says.
    pub width: Option<f64>,
}

impl Part {
    /// What its caption says it is, where it says, and what is in it with a
    /// `\\caption` whichever way it was written.
    pub fn kind(&self) -> (Option<String>, String) {
        let Some((head, rest)) = self.inside.split_once("\\captionof") else {
            return (None, self.inside.clone());
        };
        let mut input = Input::new(rest);
        let star = if input.take('*') { "*" } else { "" };
        let kind = input.group();
        let after = &rest[rest.len() - input.left()..];
        (Some(kind), format!("{head}\\caption{star}{after}"))
    }

    /// What is in it, with a picture that fills it told how wide that is.
    pub fn as_wide_as_it_is(&self) -> String {
        let Some(share) = self.width else {
            return self.inside.clone();
        };
        let width = format!("width={share}\\linewidth");
        let inside = self.inside.replace("width=\\linewidth", &width);
        inside.replace("width=\\textwidth", &width)
    }

    /// Whether there is something to look at in it, and not only a note.
    pub fn shows(&self) -> bool {
        [
            "\\includegraphics",
            "\\caption",
            "\\begin{tabular",
            "\\begin{tikz",
        ]
        .iter()
        .any(|sign| self.inside.contains(sign))
    }
}

/// Environments in environments are looked into this far.
const DEEPEST: usize = 3;

const ENVIRONMENTS: [&str; 4] = ["minipage", "subfigure", "subtable", "subcaptionblock"];

/// `0.45\textwidth` as 0.45.
pub(super) fn share(width: &str) -> Option<f64> {
    let width = width.trim();
    let number = ["\\textwidth", "\\linewidth", "\\columnwidth", "\\hsize"]
        .iter()
        .find_map(|w| width.strip_suffix(w))?
        .trim();
    let share = if number.is_empty() {
        1.0
    } else {
        number.parse().ok()?
    };
    (0.02..=1.1).contains(&share).then_some(share)
}

fn captioned(body: &str, caption: Option<String>) -> String {
    match caption.filter(|c| !c.trim().is_empty()) {
        // With the label that may be in it after it.
        Some(caption) => match caption.find("\\label") {
            Some(at) => format!("{body}\\caption{{{}}}{}", &caption[..at], &caption[at..]),
            None => format!("{body}\\caption{{{caption}}}"),
        },
        None => body.to_string(),
    }
}

/// Whether `around` only keeps parts apart.
pub(super) fn only_apart(around: &str) -> bool {
    let commands = ["hfill", "hspace", "fill", "quad", "qquad", "centering"];
    let mut words = around.split('\\');
    words.next().is_some_and(|w| w.trim().is_empty())
        && words.all(|w| {
            let w = w.trim_matches(|c: char| c.is_whitespace() || "*{}".contains(c));
            commands.contains(&w)
        })
}

/// The parts in `text`, and what is around them.
pub(super) fn split(text: &str) -> (String, Vec<Part>) {
    split_at(text, 0)
}

fn split_at(text: &str, depth: usize) -> (String, Vec<Part>) {
    let mut around = String::new();
    let mut parts = Vec::new();
    let mut input = Input::new(text);
    while let Some(c) = input.next() {
        if c != '\\' {
            around.push(c);
            continue;
        }
        let name = input.name(false);
        match name.as_str() {
            "begin" => {
                let kind = input.group();
                if !ENVIRONMENTS.contains(&kind.trim_end_matches('*')) {
                    let inside = input.environment(&kind);
                    // One that only sets how they stand holds them too.
                    if matches!(&kind[..], "center" | "centering") && depth < DEEPEST {
                        let (outer, inner) = split_at(&inside, depth + 1);
                        around.push_str(&outer);
                        parts.extend(inner);
                    } else {
                        around.push_str(&format!("\\begin{{{kind}}}{inside}\\end{{{kind}}}"));
                    }
                    continue;
                }
                while input.option().is_some() {}
                let width = share(&input.group());
                let inside = input.environment(&kind);
                parts.push(Part { inside, width });
            }
            "subfloat" | "subfigure" | "subtable" => {
                let first = input.option();
                // The first of two is for the list of figures.
                let caption = input.option().or(first);
                let body = input.group();
                parts.push(Part {
                    width: None,
                    inside: captioned(&body, caption),
                });
            }
            "subcaptionbox" => {
                input.take('*');
                let caption = input.group();
                let width = input.option().and_then(|w| share(&w));
                input.option();
                let body = input.group();
                parts.push(Part {
                    width,
                    inside: captioned(&body, Some(caption)),
                });
            }
            _ => {
                around.push('\\');
                around.push_str(&name);
                if name.chars().all(|c| c.is_ascii_alphabetic()) {
                    around.push(' ');
                }
            }
        }
    }
    (around, parts)
}

/// How many of `count` parts, as wide as `widths` say, stand in a row.
pub(super) fn in_a_row(count: usize, widths: &[f64]) -> usize {
    /// Room for the hairs that people add to 100 %.
    const ALL: f64 = 1.04;
    match widths.iter().copied().reduce(f64::max) {
        Some(_) if widths.len() == count && widths.iter().sum::<f64>() <= ALL => count,
        Some(widest) => ((ALL / widest) as usize).clamp(1, count.max(1)),
        None if count <= 3 => count.max(1),
        None if count == 4 => 2,
        None => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_found_in_each_way_of_writing_them() {
        let (around, parts) = split(
            "\\centering\\begin{subfigure}[b]{0.3\\textwidth}A\\caption{One}\\label{a}\\end{subfigure}\\hfill\\subfloat[Two\\label{b}]{B}\\subcaptionbox{Three}[.4\\linewidth]{C}\\caption{All}",
        );
        assert!(!around.contains("One") && around.contains("\\caption {All}"));
        let inside: Vec<_> = parts.iter().map(|p| p.inside.as_str()).collect();
        assert_eq!(
            inside,
            [
                "A\\caption{One}\\label{a}",
                "B\\caption{Two}\\label{b}",
                "C\\caption{Three}"
            ]
        );
        let widths: Vec<_> = parts.iter().map(|p| p.width).collect();
        assert_eq!(widths, [Some(0.3), None, Some(0.4)]);
    }

    #[test]
    fn as_many_stand_in_a_row_as_there_is_room_for() {
        assert_eq!(in_a_row(4, &[0.49; 4]), 2);
        assert_eq!(in_a_row(3, &[0.32; 3]), 3);
        assert_eq!(in_a_row(2, &[0.6, 0.38]), 2);
        assert_eq!(in_a_row(2, &[0.9; 2]), 1);
        assert_eq!(in_a_row(2, &[]), 2);
        assert_eq!(in_a_row(6, &[]), 3);
    }
}
