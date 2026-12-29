//! Code in the writing (issue #506): a few words of it in a line, `` `ls -l` ``,
//! or lines of their own between fences. The app shows it as it is and
//! changes it in a window, so nobody has to count backticks.

use std::ops::Range;

use typst_syntax::SyntaxKind;

use crate::{Document, EditError, Patch, find_node};

/// The most backticks in a row in `text`.
fn longest_ticks(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

/// The tag after a fence for the language that people call `name`. Typst
/// reads a name, and anything after it would be code.
fn tag(name: &str) -> String {
    let name = name.trim().to_lowercase();
    match name.as_str() {
        "c++" => "cpp".into(),
        "c#" => "cs".into(),
        "f#" => "fs".into(),
        _ if typst_syntax::is_ident(&name) => name,
        _ => String::new(),
    }
}

/// `text` as code on lines of its own.
pub fn code_lines(text: &str, language: Option<&str>) -> String {
    let text = text.trim_end_matches('\n');
    let ticks = "`".repeat((longest_ticks(text) + 1).max(3));
    let tag = language.map(tag).unwrap_or_default();
    format!("{ticks}{tag}\n{text}\n{ticks}")
}

/// `text`, which is one line, as code among words.
pub fn code_words(text: &str) -> String {
    match longest_ticks(text) {
        0 => format!("`{text}`"),
        n => {
            // The space after the fence keeps the first word from being
            // read as a language. Typst drops it.
            let ticks = "`".repeat((n + 1).max(3));
            let end = if text.ends_with('`') { " " } else { "" };
            format!("{ticks} {text}{end}{ticks}")
        }
    }
}

/// `text` as it is kept: with one sort of line end, and no empty lines
/// round it.
fn tidy(text: &str) -> Result<String, EditError> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let used = |l: &&str| !l.is_empty();
    let first = lines.iter().position(used);
    let last = lines.iter().rposition(used);
    match (first, last) {
        (Some(first), Some(last)) => Ok(lines[first..=last].join("\n")),
        _ => Err(EditError::WrongKind),
    }
}

/// Whether the code `raw`, as it is written, stands on lines of its own.
pub(crate) fn has_own_lines(raw: &str) -> bool {
    raw.starts_with("```") && raw.contains('\n')
}

impl Document {
    /// Whether `block` is code on lines of its own, and nothing else.
    pub(crate) fn is_code(&self, block: usize) -> bool {
        let text = &self.source()[self.blocks()[block].range.clone()];
        let root = typst_syntax::parse(text);
        let mut nodes = root.children().filter(|n| !n.kind().is_trivia());
        nodes.next().is_some_and(|n| n.kind() == SyntaxKind::Raw) && nodes.next().is_none()
    }

    /// Patch to put code in at `at`, and where the cursor goes: `lines` of
    /// its own, or among the words there.
    pub fn write_code(
        &self,
        at: usize,
        text: &str,
        language: Option<&str>,
        lines: bool,
    ) -> Result<(Patch, usize), EditError> {
        let text = tidy(text)?;
        if lines || text.contains('\n') {
            let markup = code_lines(&text, language);
            // The numbers go on after code in a step.
            if let Some(put) = self.insert_in_item(at, &markup) {
                return Ok(put);
            }
            return self.insert_piece(at, &markup);
        }
        let patch = self.insert_in_line(at, |_, _| Ok(code_words(text.trim())))?;
        let end = patch.range.start + patch.text.trim_end_matches('\n').len();
        Ok((patch, end))
    }

    /// Patch to change the code at `range`, which stays where it is. Without
    /// `lines` it goes among the words, unless it has more than one.
    pub fn change_code(
        &self,
        range: Range<usize>,
        text: &str,
        language: Option<&str>,
        lines: bool,
    ) -> Result<Patch, EditError> {
        self.owned_block_for(&range)?;
        let node = find_node(self.src.root(), 0, &range).ok_or(EditError::WrongKind)?;
        if node.kind() != SyntaxKind::Raw {
            return Err(EditError::WrongKind);
        }
        let text = tidy(text)?;
        if !lines && !text.contains('\n') {
            return Ok(Patch {
                range,
                text: code_words(text.trim()),
            });
        }
        // In an item each line goes as far in as the fence. Typst takes
        // that off again.
        let s = self.source();
        let line = s[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let before = &s[line..range.start];
        let first = before.trim_start_matches(' ');
        let sign = first.split_once(' ').filter(|(sign, _)| {
            matches!(*sign, "-" | "+") || sign.ends_with('.') && sign.len() > 1
        });
        let sign = sign.map_or(0, |(sign, _)| sign.len() + 1);
        let indent = " ".repeat(before.len() - first.len() + sign);
        let mut out = String::new();
        for (i, line) in code_lines(&text, language).split('\n').enumerate() {
            if i > 0 {
                out.push('\n');
                if !line.is_empty() {
                    out.push_str(&indent);
                }
            }
            out.push_str(line);
        }
        Ok(Patch { range, text: out })
    }
}
