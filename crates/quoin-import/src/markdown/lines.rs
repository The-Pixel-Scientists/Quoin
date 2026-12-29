// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines that mean something to Pandoc, Quarto or Obsidian and nothing to
//! Markdown, which would run them into the paragraph beside them. Each
//! becomes a paragraph of its own that says which it was.

use super::attributes::Attributes;
use super::gather::capital;
use crate::boxes;
use crate::model::{Block, Inline};

/// Characters nobody types, which start such a paragraph.
const OPEN: char = '\u{f0000}';
const CLOSE: char = '\u{f0001}';
const BREAK: char = '\u{f0002}';

/// What a paragraph stands for, when it is one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sign {
    /// `::: {.note}`, by its number.
    Open(usize),
    /// `:::`
    Close,
    PageBreak,
}

impl Sign {
    pub(super) fn read(text: &str) -> Option<Self> {
        let mut letters = text.trim().chars();
        match letters.next()? {
            OPEN => letters.as_str().parse().ok().map(Self::Open),
            CLOSE => Some(Self::Close),
            BREAK => Some(Self::PageBreak),
            _ => None,
        }
    }
}

/// The signs that close the code being read, and how many it takes.
#[derive(Debug, Default)]
pub(super) struct Code(Option<(char, usize)>);

impl Code {
    /// Whether the next line is in a block of code, or opens or closes one.
    pub(super) fn holds(&mut self, line: &str) -> bool {
        let inner = line.trim();
        let run = |c: char| inner.chars().take_while(|l| *l == c).count();
        if let Some((sign, length)) = self.0 {
            if run(sign) >= length && inner.chars().all(|c| c == sign) {
                self.0 = None;
            }
            return true;
        }
        let sign = ['`', '~'].into_iter().find(|c| run(*c) >= 3);
        self.0 = sign.map(|sign| (sign, run(sign)));
        sign.is_some()
    }
}

/// The text with those lines as paragraphs, and what the blocks it opens
/// say of themselves. `vault` is for a file of Obsidian's, where `%%` hides
/// what is between two of them.
pub(super) fn signs(text: &str, vault: bool) -> (String, Vec<Attributes>) {
    let mut out = String::with_capacity(text.len());
    let mut blocks = Vec::new();
    let mut code = Code::default();
    let mut hidden = false;
    // Between a pair of dollar signs on lines of their own.
    let mut maths = false;
    // An equation in LaTeX with no dollar signs, up to where it is read.
    let mut equation: Option<(String, String)> = None;
    // Among the items of a list, where an equation is set in as they are.
    let mut listed = false;
    let mut next = 0;
    for line in text.split_inclusive('\n') {
        let line_at = next;
        next += line.len();
        let inner = line.trim();
        let set_in = line.starts_with([' ', '\t']);
        listed = is_item(inner) || listed && (set_in || inner.is_empty());
        if code.holds(line) {
            out.push_str(line);
            continue;
        }
        if let Some((tex, end)) = equation.as_mut() {
            tex.push_str(line);
            if inner.ends_with(end.as_str()) {
                out.push_str(&dollars(tex, listed));
                equation = None;
            }
            continue;
        }
        // An empty line ends an equation that nothing closes.
        let dollars_here = outside_code(line, "$$").len() % 2 == 1;
        if maths || dollars_here {
            maths = maths != dollars_here && !inner.is_empty();
            out.push_str(line);
            continue;
        }
        if let Some(name) = environment(inner) {
            let end = format!("\\end{{{name}}}");
            match inner.ends_with(&end) {
                true => out.push_str(&dollars(line, listed)),
                false => equation = Some((line.to_string(), end)),
            }
            continue;
        }
        // LaTeX's own brackets, which chat assistants write (issue #568).
        if inner == "\\[" && closes(&text[line_at..]) {
            equation = Some((line.to_string(), "\\]".to_string()));
            continue;
        }
        if inner.matches("\\[").count() == 1
            && let Some(tex) = in_brackets(inner, "\\[", "\\]")
        {
            let indent = &line[..line.len() - line.trim_start().len()];
            out.push_str(&dollars(&format!("{indent}{tex}"), listed));
            continue;
        }
        let line = &bracketed(line);
        // Pandoc's short way to say it, which Markdown's reader drops.
        if let Some(words) = inner.strip_suffix("{-}").filter(|w| w.starts_with('#')) {
            out.push_str(&format!("{words}{{.unnumbered}}\n"));
            continue;
        }
        if let Some(title) = callout(line) {
            out.push_str(&title);
            continue;
        }
        let hides = if vault {
            outside_code(line, "%%")
        } else {
            Vec::new()
        };
        if hidden || !hides.is_empty() {
            let mut from = 0;
            for at in hides {
                if !hidden {
                    out.push_str(&line[from..at]);
                }
                hidden = !hidden;
                from = at + 2;
            }
            if !hidden {
                out.push_str(&line[from..]);
            }
            if !out.ends_with('\n') {
                out.push('\n');
            }
            continue;
        }
        let sign = if inner.starts_with(":::") {
            match inner.trim_start_matches(':').trim() {
                "" => Some(CLOSE.to_string()),
                said => {
                    blocks.push(Attributes::of_block(said));
                    Some(format!("{OPEN}{}", blocks.len() - 1))
                }
            }
        } else {
            matches!(
                inner,
                "\\newpage" | "\\pagebreak" | "\\clearpage" | "{{< pagebreak >}}"
            )
            .then(|| BREAK.to_string())
        };
        match sign {
            Some(sign) => {
                // It stays in the list item it is in.
                let indent = &line[..line.len() - line.trim_start().len()];
                let indent = indent.trim_matches(['\r', '\n']);
                out.push_str(&format!("\n{indent}{sign}\n\n"));
            }
            None => out.extend(line.chars().filter(|c| !matches!(*c, OPEN | CLOSE | BREAK))),
        }
    }
    // It never ended, so it was none.
    if hidden {
        return signs(text, false);
    }
    out.extend(equation.map(|(tex, _)| tex));
    (out, blocks)
}

/// Where `sign` is in `line`, but for what is in code there.
pub(super) fn outside_code(line: &str, sign: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(rest) = line.get(at..).filter(|r| !r.is_empty()) {
        if rest.starts_with(sign) {
            out.push(at);
            at += sign.len();
            continue;
        }
        let ticks = rest.len() - rest.trim_start_matches('`').len();
        let letter = rest.chars().next().map_or(1, char::len_utf8);
        if ticks == 0 {
            at += letter;
            continue;
        }
        // Code goes on to as many signs as it starts with.
        let mut close = at + ticks;
        let mut end = None;
        while let Some(next) = line[close..].find('`') {
            let from = close + next;
            let run = line[from..].len() - line[from..].trim_start_matches('`').len();
            close = from + run;
            if run == ticks {
                end = Some(close);
                break;
            }
        }
        at = end.unwrap_or(at + ticks);
    }
    out
}

/// Whether a line starts an item of a list.
fn is_item(line: &str) -> bool {
    let words = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let signs: &[char] = match words.len() < line.len() {
        true => &['.', ')'],
        false => &['-', '*', '+'],
    };
    words
        .strip_prefix(signs)
        .is_some_and(|w| w.starts_with(' '))
}

/// Whether an equation that `text` starts with, on lines of its own, ends
/// before the next empty line.
fn closes(text: &str) -> bool {
    let lines = text.lines().skip(1).map(str::trim);
    let mut lines = lines.take_while(|l| !l.is_empty());
    lines.any(|l| l.ends_with("\\]"))
}

/// What is between `open`, which `text` starts with, and `close`, which it
/// ends with, where that is an equation. In Markdown the same signs are only
/// brackets, which some programs write for those round a note such as [1].
fn in_brackets<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let inside = text.strip_prefix(open)?.strip_suffix(close)?.trim();
    let sign = inside.contains(['^', '_', '=', '<', '>', '+'])
        || inside.match_indices('\\').any(|(at, _)| {
            let next = inside[at + 1..].chars().next();
            next.is_some_and(|c| c.is_ascii_alphabetic())
        });
    // A word is no name of a quantity.
    let word = inside
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.chars().count() > 3);
    let is = !inside.is_empty() && !inside.contains('$') && (sign || open == "\\(" && !word);
    is.then_some(inside)
}

/// The line with the equations that stand between LaTeX's brackets between
/// dollar signs.
pub(super) fn bracketed(line: &str) -> String {
    let mut line = line.to_string();
    for (open, close, sign) in [("\\(", "\\)", "$"), ("\\[", "\\]", "$$")] {
        for at in outside_code(&line, open).into_iter().rev() {
            // A backslash before it is of a sign that is meant as it is.
            let Some(length) = line[at..]
                .find(close)
                .filter(|_| !line[..at].ends_with('\\'))
            else {
                continue;
            };
            let range = at..at + length + close.len();
            if let Some(tex) = in_brackets(&line[range.clone()], open, close) {
                let made = format!("{sign}{tex}{sign}");
                line.replace_range(range, &made);
            }
        }
    }
    line
}

/// The name of the environment of LaTeX's that a line starts, when it is
/// one that needs no dollar signs.
fn environment(line: &str) -> Option<&str> {
    let (name, _) = line.strip_prefix("\\begin{")?.split_once('}')?;
    let known = [
        "equation", "align", "gather", "multline", "eqnarray", "flalign",
    ];
    let bare = name.strip_suffix('*').unwrap_or(name);
    known.contains(&bare).then_some(name)
}

/// Stands before the title of a callout that has its own.
const TITLED: char = '\u{E0A1}';

/// Whether `body` starts with a title of its own, which it then has without
/// its sign.
pub(super) fn take_title(body: &mut [Block]) -> bool {
    let Some(Block::Paragraph(line)) = body.first_mut() else {
        return false;
    };
    let Some(Inline::Marked(_, title)) = line.first_mut() else {
        return false;
    };
    match title.first_mut() {
        Some(Inline::Text(text)) if text.starts_with(TITLED) => {
            text.remove(0);
            if text.is_empty() {
                title.remove(0);
            }
            true
        }
        _ => false,
    }
}

/// `> [!info] Tides` as one of GitHub's five kinds with a title in it. Those
/// five need nothing when they have no title.
fn callout(line: &str) -> Option<String> {
    let end = line.find(|c: char| !matches!(c, '>' | ' ' | '\t'))?;
    let (signs, rest) = line.split_at(end);
    if !signs.contains('>') {
        return None;
    }
    let (kind, title) = rest.strip_prefix("[!")?.split_once(']')?;
    if !kind.starts_with(char::is_alphabetic) || kind.contains('[') {
        return None;
    }
    let folds = title.starts_with(['+', '-']);
    let title = title.strip_prefix(['+', '-']).unwrap_or(title).trim();
    let known = ["note", "tip", "important", "warning", "caution"];
    let kind = kind.to_ascii_lowercase();
    if title.is_empty() && !folds && known.contains(&kind.as_str()) {
        return None;
    }
    let kind = kind.split('|').next().unwrap_or(&kind);
    let title = match title {
        "" => capital(kind),
        title => title.replace("**", ""),
    };
    let signs = signs.trim_end();
    // Words somebody else wrote, and no box, however Obsidian draws them.
    if matches!(kind, "quote" | "cite") {
        return Some(format!("{signs} **{title}**\n{signs}\n"));
    }
    let of = boxes::callout(kind).to_uppercase();
    Some(format!(
        "{signs} [!{of}]\n{signs} **{TITLED}{title}**\n{signs}\n"
    ))
}

/// An equation of LaTeX's between dollar signs, with its name after it.
/// Where that stands in an item of a list, it stays in it.
fn dollars(tex: &str, listed: bool) -> String {
    let start = tex.trim_start_matches(['\r', '\n']);
    let indent = &start[..start.len() - start.trim_start().len()];
    let indent = if listed { indent } else { "" };
    let tex = tex.trim();
    let bare = tex.strip_prefix("\\[").and_then(|t| t.strip_suffix("\\]"));
    let mut tex = bare.unwrap_or(tex).to_string();
    let mut name = None;
    // Bookdown writes it its own way.
    for (open, close) in [("\\label{", '}'), ("(\\#", ')')] {
        while let Some(at) = tex.find(open) {
            let Some(length) = tex[at + open.len()..].find(close) else {
                break;
            };
            let end = at + open.len() + length;
            name.get_or_insert_with(|| tex[at + open.len()..end].to_string());
            tex.replace_range(at..=end, "");
        }
    }
    for sign in [
        "\\begin{equation}",
        "\\end{equation}",
        "\\begin{equation*}",
        "\\end{equation*}",
    ] {
        tex = tex.replace(sign, "");
    }
    // An empty line would end it.
    let lines: Vec<&str> = tex.lines().filter(|l| !l.trim().is_empty()).collect();
    let name = name.map(|n| format!(" {{#{n}}}")).unwrap_or_default();
    if indent.is_empty() {
        return format!("\n$$\n{}\n$$ {}\n\n", lines.join("\n"), name.trim());
    }
    let lines: String = lines
        .iter()
        .map(|l| format!("{indent}{}\n", l.trim()))
        .collect();
    format!("\n{indent}$$\n{lines}{indent}$$ {}\n\n", name.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_become_paragraphs_but_not_in_code() {
        let (text, blocks) = signs(
            "a\n::: {.note #b}\nc\n:::\n```\n:::\n\\newpage\n```\n  \\newpage\n",
            false,
        );
        assert_eq!(
            text,
            "a\n\n\u{f0000}0\n\nc\n\n\u{f0001}\n\n```\n:::\n\\newpage\n```\n\n  \u{f0002}\n\n"
        );
        assert_eq!(blocks[0].id.as_deref(), Some("b"));
        assert_eq!(Sign::read("\u{f0000}12"), Some(Sign::Open(12)));
        assert_eq!(Sign::read("words"), None);
    }

    #[test]
    fn titles_of_boxes_and_equations_of_latex() {
        let read = |text| signs(text, false).0;
        assert_eq!(
            read("> [!info]- Tides\n> a\n"),
            "> [!NOTE]\n> **\u{E0A1}Tides**\n>\n> a\n"
        );
        assert_eq!(
            read("> [!question]\n> a\n"),
            "> [!WARNING]\n> **\u{E0A1}Question**\n>\n> a\n"
        );
        assert_eq!(read("> [!quote] Pepys\n> a\n"), "> **Pepys**\n>\n> a\n");
        assert_eq!(read("> [!note]\n> a\n"), "> [!note]\n> a\n");
        assert_eq!(
            read("\\begin{equation}\n  x (\\#eq:a)\n\\end{equation}\n"),
            "\n$$\n  x \n$$ {#eq:a}\n\n"
        );
        // One that has others in it, and one on a line of its own.
        let inner = "\\begin{equation}\n\\begin{split}\na\n\\end{split}\n\\end{equation}\nb\n";
        assert_eq!(
            read(inner),
            "\n$$\n\\begin{split}\na\n\\end{split}\n$$ \n\nb\n"
        );
        assert_eq!(
            read("\\begin{align*}a\\end{align*}\n::: a\n"),
            "\n$$\n\\begin{align*}a\\end{align*}\n$$ \n\n\n\u{f0000}0\n\n"
        );
        // What is between dollar signs stays.
        for text in [
            "$$\n\\begin{aligned}\na\n\\end{aligned}\n$$ {#eq-a}\n",
            "$$\n\\begin{align}\na\n\\end{align}\n$$\n",
            "\\begin{aligned}\n",
        ] {
            assert_eq!(read(text), text);
        }
        assert_eq!(read("# A {-}\n"), "# A {.unnumbered}\n");
        // LaTeX's own brackets (#568).
        let is = |text, made: &str| assert_eq!(read(text), made);
        is(
            "So \\(E = mc^2\\) and \\( n \\).\n",
            "So $E = mc^2$ and $n$.\n",
        );
        is(
            "a\n\\[\nx = \\frac{a}{b}\n\\]\nb\n",
            "a\n\n$$\nx = \\frac{a}{b}\n$$ \n\nb\n",
        );
        is("\\[ x = 1 \\]\n", "\n$$\nx = 1\n$$ \n\n");
        is("so \\[x = 1\\] is\n", "so $$x = 1$$ is\n");
        is(
            "1. One:\n   \\[\n   x\n   \\]\n",
            "1. One:\n\n   $$\n   x\n   $$ \n\n",
        );
        for text in [
            "Tides\\[1\\] and \\[Smith 2020\\]\n",
            "\\(see below\\)\n",
            "`\\(x\\)` and \\\\(x\\)\n",
            "\\[\nx\n\ny\n",
        ] {
            is(text, text);
        }
        assert_eq!(read("\\begin{align}\na"), "\\begin{align}\na");
    }

    #[test]
    fn what_obsidian_hides() {
        let text = "a %%b%% c\n%%\nd\n%%\ne\n";
        assert_eq!(signs(text, true).0, "a  c\n\ne\n");
        assert_eq!(signs(text, false).0, text);
        // Not in code, and not to the end of the file.
        for text in ["`%%time` a\nb\n", "a %% b\nc\n"] {
            assert_eq!(signs(text, true).0, text);
        }
    }
}
