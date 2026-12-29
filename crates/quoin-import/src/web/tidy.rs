// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs of a web page as the paragraphs that a browser shows.

use crate::model::{Align, Block, Inline, plain};

/// Ends a paragraph: its runs go to `out`, with the spaces that a browser
/// shows and no others. Two new lines in a row end one too.
pub fn closed(runs: &mut Vec<Inline>, align: Align, out: &mut Vec<Block>) {
    let mut runs = std::mem::take(runs);
    spaces(&mut runs, &mut true);
    let mut part = Vec::new();
    let mut breaks = 0;
    for run in runs {
        let blank = matches!(&run, Inline::Text(t) if t.trim_matches([' ', '\n']).is_empty());
        if matches!(run, Inline::LineBreak) {
            breaks += 1;
            continue;
        }
        if blank && (breaks > 0 || part.is_empty()) {
            continue;
        }
        if breaks > 1 {
            paragraph(std::mem::take(&mut part), align, out);
        } else if breaks == 1 && !part.is_empty() {
            part.push(Inline::LineBreak);
        }
        breaks = 0;
        part.push(run);
    }
    paragraph(part, align, out);
}

fn paragraph(mut runs: Vec<Inline>, align: Align, out: &mut Vec<Block>) {
    trim_end(&mut runs);
    let made = match runs.len() {
        0 => return,
        1 => match runs.pop() {
            Some(Inline::Picture(mut p)) => {
                p.side = align;
                return out.push(Block::Picture(p));
            }
            Some(Inline::DisplayMath(typst)) => {
                return out.push(Block::Math { typst, label: None });
            }
            Some(Inline::Text(t)) if t.trim_matches(['\u{a0}', ' ']).is_empty() => return,
            Some(run) => Block::Paragraph(vec![run]),
            None => return,
        },
        _ => Block::Paragraph(runs),
    };
    match (align, out.last_mut()) {
        (Align::Auto | Align::Left, _) => out.push(made),
        (_, Some(Block::Aligned(side, inside))) if *side == align => inside.push(made),
        _ => out.push(Block::Aligned(align, vec![made])),
    }
}

/// Makes one space of all that stand together, however they are marked.
/// `spaced` is whether there is one before, or none is wanted.
fn spaces(runs: &mut [Inline], spaced: &mut bool) {
    let one = |text: &str, spaced: &mut bool| {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            let space = matches!(c, ' ' | '\n' | '\t' | '\r' | '\u{c}');
            if !space {
                out.push(c);
            } else if !*spaced {
                out.push(' ');
            }
            *spaced = space;
        }
        out
    };
    for run in runs {
        match run {
            Inline::Text(t) | Inline::Code(t) => *t = one(t, spaced),
            Inline::Marked(_, body) | Inline::Link { body, .. } => spaces(body, spaced),
            Inline::LineBreak | Inline::DisplayMath(_) => *spaced = true,
            _ => *spaced = false,
        }
    }
}

fn trim_end(runs: &mut Vec<Inline>) {
    while let Some(last) = runs.last_mut() {
        let empty = match last {
            Inline::Text(t) | Inline::Code(t) => {
                t.truncate(t.trim_end_matches(' ').len());
                t.is_empty()
            }
            Inline::Marked(_, body) | Inline::Link { body, .. } => {
                trim_end(body);
                body.is_empty()
            }
            Inline::LineBreak => true,
            _ => false,
        };
        if !empty {
            break;
        }
        runs.pop();
    }
}

/// Takes the number of a note, such as `1.` or `[1]`, off its start, as
/// Typst writes it.
pub fn without_label(blocks: &mut [Block], label: &str) {
    let bare = |t: &str| {
        t.trim_matches(|c: char| c.is_whitespace() || "[]().:^*".contains(c))
            .to_string()
    };
    let label = bare(label);
    let Some(Block::Paragraph(runs)) = blocks.first_mut() else {
        return;
    };
    let Some(first) = runs.first_mut().filter(|_| !label.is_empty()) else {
        return;
    };
    if bare(&plain(std::slice::from_ref(first))) == label {
        runs.remove(0);
    } else if let Inline::Text(t) = first {
        let start = t.trim_start_matches(['[', '(', ' ', '\u{a0}']);
        let after = start.strip_prefix(label.as_str());
        let ends = |a: &&str| a.starts_with([' ', '\u{a0}', '.', ')', ']', ':']);
        if let Some(after) = after.filter(ends) {
            *t = after
                .trim_start_matches([' ', '\u{a0}', '.', ')', ']', ':'])
                .into();
        }
    }
    if let Some(Inline::Text(t)) = runs.first_mut() {
        *t = t
            .trim_start_matches([' ', '\u{a0}', '.', ')', ']', ':'])
            .into();
    }
}
