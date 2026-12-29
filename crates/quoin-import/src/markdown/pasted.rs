// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text written in Markdown that is pasted into a document, such as an
//! answer copied from a chat or part of a README (issue #529).

use super::*;
use crate::model::each_label;

/// The most that is read, in bytes.
const LONGEST: usize = 1_000_000;

/// What `text` says in Markdown, or `None` where it is only words, or may be:
/// a line of code or a list has signs of its own.
pub fn pasted(text: &str) -> Option<Vec<Block>> {
    if text.len() > LONGEST || !is_markdown(text) {
        return None;
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (mut pictures, mut notes) = (Pictures::default(), Notes::default());
    let (text, divs) = lines::signs(&tables::redrawn(&text), false);
    let mut reader = Reader {
        source: &text,
        events: Parser::new_ext(&text, options())
            .into_offset_iter()
            .collect(),
        at: 0,
        depth: 0,
        // It is from nowhere, so nothing is read from beside it.
        folder: None,
        options: options(),
        pandoc: false,
        names: false,
        divs,
        pictures: &mut pictures,
        notes: &mut notes,
        footnotes: HashMap::new(),
        works: Works::default(),
        missing: Vec::new(),
        alt: Vec::new(),
        id: None,
    };
    let mut blocks = reader.blocks();
    let footnotes = std::mem::take(&mut reader.footnotes);
    each_runs(&mut blocks, &mut |runs| {
        each_run(runs, &mut |run| settle(run, &footnotes));
    });
    // One written out in the text would need a file in the folder.
    blocks.retain_mut(|b| match b {
        Block::Picture(_) => false,
        Block::Figure { content, .. } => !matches!(**content, Block::Picture(_)),
        _ => true,
    });
    each_label(&mut blocks, &mut |label| *label = None);
    tight(&mut blocks);
    (!blocks.is_empty()).then_some(blocks)
}

/// What a run is in a document that has names and files of its own.
fn settle(run: &mut Inline, footnotes: &HashMap<String, Vec<Block>>) {
    match run {
        Inline::Footnote { name, body } if body.is_empty() => {
            let mut words = footnotes.get(name).cloned().unwrap_or_default();
            each_runs(&mut words, &mut |runs| {
                runs.retain(|r| !matches!(r, Inline::Footnote { .. }));
                each_run(runs, &mut |run| settle(run, &HashMap::new()));
            });
            *run = match words.is_empty() {
                true => Inline::Text(String::new()),
                false => Inline::Footnote {
                    name: String::new(),
                    body: words,
                },
            };
        }
        Inline::Link { url, body } if !goes_out(url) => {
            *run = only_words(std::mem::take(body));
        }
        Inline::Jump { body, .. } => *run = only_words(std::mem::take(body)),
        Inline::Picture(picture) => *run = Inline::Text(picture.alt.clone()),
        _ => {}
    }
}

/// Whether an address means the same in another document.
fn goes_out(url: &str) -> bool {
    let known = ["https://", "http://", "mailto:", "tel:"];
    url.len() <= 8000 && known.iter().any(|k| url.starts_with(k))
}

/// Lists without the empty lines that people leave between the items.
fn tight(blocks: &mut [Block]) {
    for block in blocks {
        match block {
            Block::List { items, loose, .. } => {
                *loose = *loose && items.iter().flatten().any(is_long);
                items.iter_mut().for_each(|i| tight(i));
            }
            Block::Quote(inside) => tight(inside),
            _ => {}
        }
    }
}

fn is_long(block: &Block) -> bool {
    !matches!(block, Block::Paragraph(_) | Block::List { .. })
}

/// Whether `text` has signs that hardly anything but Markdown has. One star,
/// a dash or a number may be what somebody typed, and a line with one `#`
/// may be from a program.
fn is_markdown(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let heading = |line: &str| {
        let words = line.trim_start_matches('#');
        let level = line.len() - words.len();
        ((1..=6).contains(&level) && words.starts_with(' ') && !words.trim().is_empty())
            .then_some(level)
    };
    let row = |line: &str| {
        let bare = line.trim_matches('|');
        line.contains('|')
            && bare.contains('-')
            && bare.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
    };
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(0);
    let title = lines.get(first).is_some_and(|l| heading(l) == Some(1))
        && lines.get(first + 1).is_some_and(|l| l.is_empty())
        && lines.len() > first + 2;
    let mut code = Code::default();
    let mut fenced = false;
    let signs = text.lines().any(|line| {
        if code.holds(line) {
            fenced |= line.trim_start().starts_with("```");
            return false;
        }
        let line = line.trim();
        heading(line).is_some_and(|level| level > 1)
            || is_marked(line)
            || lines::bracketed(line) != line
            || has_equation(line)
            || ["](https://", "](http://"]
                .iter()
                .any(|sign| line.find(sign).is_some_and(|at| line[..at].contains('[')))
    });
    let table = lines.windows(2).any(|w| w[0].contains('|') && row(w[1]));
    title || signs || fenced || table
}

/// Whether `line` has an equation between dollar signs, or starts one, and not
/// two prices or the names of a program's.
fn has_equation(line: &str) -> bool {
    if line == "$$" || line == "\\[" {
        return true;
    }
    let signs = outside_code(line, "$");
    signs.windows(2).any(|pair| {
        let inside = &line[pair[0] + 1..pair[1]];
        let command = inside.match_indices('\\').any(|(at, _)| {
            let next = inside[at + 1..].chars().next();
            next.is_some_and(|c| c.is_ascii_alphabetic())
        });
        inside.trim() == inside
            && !inside.is_empty()
            && (command || inside.contains(['^']) || inside.contains(" = "))
    })
}

/// Whether `line` has words between two pairs of stars.
fn is_marked(line: &str) -> bool {
    let mut pairs = line.match_indices("**").map(|(at, _)| at);
    while let (Some(open), Some(close)) = (pairs.next(), pairs.next()) {
        let words = &line[open + 2..close];
        let apart = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        if !words.is_empty()
            && words.trim() == words
            && apart(line[..open].chars().next_back())
            && apart(line[close + 2..].chars().next())
        {
            return true;
        }
    }
    false
}
