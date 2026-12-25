// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines that mean something to Pandoc, Quarto or Obsidian and nothing to
//! Markdown, which would run them into the paragraph beside them. Each
//! becomes a paragraph of its own that says which it was.

use super::attributes::Attributes;
use super::gather::capital;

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
    // An equation in LaTeX with no dollar signs, up to where it is read.
    let mut equation: Option<String> = None;
    for line in text.split_inclusive('\n') {
        let inner = line.trim();
        if code.holds(line) {
            out.push_str(line);
            continue;
        }
        if let Some(tex) = equation.as_mut() {
            tex.push_str(line);
            if inner.starts_with("\\end{") {
                out.push_str(&dollars(tex));
                equation = None;
            }
            continue;
        }
        let environments = ["equation", "align", "gather", "multline", "eqnarray"];
        let starts = inner
            .strip_prefix("\\begin{")
            .is_some_and(|name| environments.iter().any(|e| name.starts_with(e)));
        if starts {
            equation = Some(line.to_string());
            continue;
        }
        // Pandoc's short way to say it, which Markdown's reader drops.
        if let Some(words) = inner.strip_suffix("{-}").filter(|w| w.starts_with('#')) {
            out.push_str(&format!("{words}{{.unnumbered}}\n"));
            continue;
        }
        if let Some(title) = callout(line) {
            out.push_str(&title);
            continue;
        }
        if vault && (hidden || inner.contains("%%")) {
            for (n, part) in line.split("%%").enumerate() {
                hidden ^= n > 0;
                if !hidden {
                    out.push_str(part);
                }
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
    out.extend(equation);
    (out, blocks)
}

/// `> [!info] Tides` as the title of a box. The five kinds that GitHub has
/// are read elsewhere when they have no title.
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
    let title = match title {
        "" => capital(kind.split('|').next().unwrap_or(&kind)),
        title => title.replace("**", ""),
    };
    let signs = signs.trim_end();
    Some(format!("{signs} **{title}**\n{signs}\n"))
}

/// An equation of LaTeX's between dollar signs, with its name after it.
fn dollars(tex: &str) -> String {
    let mut tex = tex.trim().to_string();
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
    format!("\n$$\n{}\n$$ {}\n\n", lines.join("\n"), name.trim())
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
        assert_eq!(read("> [!info]- Tides\n> a\n"), "> **Tides**\n>\n> a\n");
        assert_eq!(read("> [!question]\n> a\n"), "> **Question**\n>\n> a\n");
        assert_eq!(read("> [!note]\n> a\n"), "> [!note]\n> a\n");
        assert_eq!(
            read("\\begin{equation}\n  x (\\#eq:a)\n\\end{equation}\n"),
            "\n$$\n  x \n$$ {#eq:a}\n\n"
        );
        assert_eq!(read("# A {-}\n"), "# A {.unnumbered}\n");
        assert_eq!(read("\\begin{align}\na"), "\\begin{align}\na");
    }

    #[test]
    fn what_obsidian_hides() {
        let text = "a %%b%% c\n%%\nd\n%%\ne\n";
        assert_eq!(signs(text, true).0, "a  c\n\ne\n");
        assert_eq!(signs(text, false).0, text);
    }
}
