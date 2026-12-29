// SPDX-License-Identifier: AGPL-3.0-or-later
//! LaTeX source before it is read: files put together, comments taken out,
//! and the text the reader works through, where macros unfold in place.

use std::path::{Component, Path};

use crate::model::Form;

/// Files that include each other deeper than this include themselves.
const MAX_INCLUDES: usize = 12;
/// The most text the files may add up to.
const MAX_BYTES: usize = 60 * 1024 * 1024;
/// The most text macros may unfold to, for each byte of the document and
/// for any document, so one that calls itself ends.
const MAX_UNFOLDED: (usize, usize) = (20, 1_000_000);
/// Stands where a macro ended, so that its last command's name does too.
pub const END: char = '\u{3}';
/// Environments whose text is taken as it stands.
pub const VERBATIM: &[&str] = &[
    "verbatim",
    "verbatim*",
    "Verbatim",
    "lstlisting",
    "minted",
    "comment",
    "alltt",
    "Highlighting",
];

/// Puts the files a document includes in their places.
pub struct Files<'a> {
    folder: &'a Path,
    bytes: usize,
    pub missing: Vec<String>,
}

impl<'a> Files<'a> {
    pub fn new(folder: &'a Path) -> Self {
        Self {
            folder,
            bytes: 0,
            missing: Vec::new(),
        }
    }

    /// A text file named from the document's folder. Only files of LaTeX's
    /// own kinds are read, as the rest of the disk is none of a document's
    /// business.
    pub fn read(&mut self, name: &str, extension: &str) -> Option<String> {
        let name = name.trim().trim_matches('"').replace('\\', "/");
        let plain = Path::new(&name).components().all(|c| {
            matches!(
                c,
                Component::Normal(_) | Component::CurDir | Component::ParentDir
            )
        });
        if name.is_empty() || !plain {
            return None;
        }
        [format!("{name}.{extension}"), name]
            .iter()
            .filter(|n| {
                let kind = n.rsplit('.').next().unwrap_or_default();
                matches!(kind, "tex" | "bib" | "ltx" | "tikz" | "pgf" | "sty" | "def")
            })
            .find_map(|n| {
                let path = self.folder.join(n);
                let size = std::fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
                self.bytes = self.bytes.saturating_add(usize::try_from(size).ok()?);
                (self.bytes <= MAX_BYTES).then(|| std::fs::read(path).ok())?
            })
            .map(decode)
    }

    /// `text` without its comments and with its files put in.
    pub fn assemble(&mut self, text: &str, depth: usize) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(['\\', '%']) {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            if let Some(comment) = rest.strip_prefix('%') {
                // The line's end goes too, and what indents the next, but a
                // blank line after it still ends the paragraph.
                let line = comment.find('\n').map_or(comment.len(), |n| n + 1);
                rest = comment[line..].trim_start_matches([' ', '\t']);
                continue;
            }
            let name: String = rest[1..]
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect();
            let after = &rest[1 + name.len()..];
            if name.is_empty() {
                // `\%` and the like.
                let end = 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
                out.push_str(&rest[..end]);
                rest = &rest[end..];
                continue;
            }
            match name.as_str() {
                "begin" => {
                    let kind = VERBATIM.iter().find(|v| {
                        after
                            .strip_prefix('{')
                            .is_some_and(|a| a.starts_with(&format!("{v}}}")))
                    });
                    if let Some(kind) = kind {
                        let close = format!("\\end{{{kind}}}");
                        let end = rest.find(&close).map_or(rest.len(), |n| n + close.len());
                        if *kind != "comment" {
                            out.push_str(&rest[..end]);
                        }
                        rest = &rest[end..];
                        continue;
                    }
                }
                "verb" | "lstinline" => {
                    let from = after.trim_start_matches('*');
                    if let Some(mark) = from.chars().next().filter(|c| !"{[ ".contains(*c)) {
                        let body = &from[mark.len_utf8()..];
                        if let Some(end) = body.find([mark, '\n']) {
                            let end = rest.len() - body.len() + end + 1;
                            out.push_str(&rest[..end]);
                            rest = &rest[end..];
                            continue;
                        }
                    } else if let Some(end) = braced(from).filter(|_| name == "lstinline") {
                        let end = rest.len() - from.len() + end;
                        out.push_str(&rest[..end]);
                        rest = &rest[end..];
                        continue;
                    }
                }
                "href" | "url" | "nolinkurl" | "path" => {
                    // A percent sign belongs to an address, but for one at
                    // the end of a line (issue #572).
                    if let Some(end) = braced(after) {
                        out.push_str(&rest[..1 + name.len()]);
                        let mut lines = after[..end].split("%\n");
                        out.push_str(lines.next().unwrap_or_default());
                        for line in lines {
                            out.push_str(line.trim_start_matches([' ', '\t']));
                        }
                        rest = &after[end..];
                        continue;
                    }
                }
                "mintinline" => {
                    let code = braced(after).and_then(|l| Some(l + braced(&after[l..])?));
                    if let Some(end) = code {
                        out.push_str(&rest[..1 + name.len() + end]);
                        rest = &after[end..];
                        continue;
                    }
                }
                "endinput" => return out,
                "input" | "include" | "subfile" | "subfileinclude" | "import" | "subimport" => {
                    if let Some((file, end)) = included(&name, after) {
                        rest = &after[end..];
                        match self.read(&file, "tex") {
                            Some(text) if depth < MAX_INCLUDES => {
                                let text = self.assemble(&text, depth + 1);
                                // A file with a preamble of its own.
                                let inside = text
                                    .split_once("\\begin{document}")
                                    .map(|(_, body)| body.split("\\end{document}").next());
                                out.push_str(inside.flatten().unwrap_or(&text));
                            }
                            Some(_) => {}
                            None => self.missing.push(file),
                        }
                        continue;
                    }
                }
                _ => {}
            }
            out.push_str(&rest[..1 + name.len()]);
            rest = after;
        }
        out.push_str(rest);
        out
    }
}

/// Where the group in braces that `text` starts with ends, past its options.
/// None goes past the end of its paragraph.
fn braced(text: &str) -> Option<usize> {
    let text = text.split("\n\n").next()?;
    let mut from = text.trim_start();
    if from.starts_with('[') {
        from = from[from.find(']')? + 1..].trim_start();
    }
    let mut deep = 0;
    let mut escaped = false;
    for (at, c) in from.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => deep += 1,
            '}' => deep -= 1,
            _ => {}
        }
        match (at, deep) {
            (0, 0) => return None,
            (_, 0) => return Some(text.len() - from.len() + at + 1),
            _ => {}
        }
    }
    None
}

/// The file an `\input` names, and where what follows it starts.
fn included(command: &str, after: &str) -> Option<(String, usize)> {
    let group = |from: usize| -> Option<(String, usize)> {
        let text = after.get(from..)?;
        let open = from + (text.len() - text.trim_start().len());
        let inside = after[open..].strip_prefix('{')?;
        let end = inside.find('}')?;
        Some((inside[..end].trim().to_string(), open + 1 + end + 1))
    };
    let (first, end) = match group(0) {
        Some(found) => found,
        None => {
            // `\input file`, as TeX itself has it.
            let name = after.trim_start_matches([' ', '\t']);
            let start = after.len() - name.len();
            let length = name.find(|c: char| c.is_whitespace() || c == '\\' || c == '}')?;
            if start == 0 || length == 0 {
                return None;
            }
            (name[..length].to_string(), start + length)
        }
    };
    if first.contains(['#', '\\']) {
        return None;
    }
    if command.ends_with("import") {
        let (second, end) = group(end)?;
        return Some((format!("{}/{second}", first.trim_end_matches('/')), end));
    }
    Some((first, end))
}

/// Older files are in Latin-1.
pub fn decode(bytes: Vec<u8>) -> String {
    crate::text(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|b| char::from(*b)).collect())
}

/// The text still to be read. Macros put what they stand for back in front.
#[derive(Default)]
pub struct Input {
    /// Last character first, so that both ends of the work are cheap.
    rest: Vec<char>,
    unfolded: usize,
    most: usize,
}

impl Input {
    pub fn new(text: &str) -> Self {
        Self {
            rest: text.chars().rev().collect(),
            unfolded: 0,
            most: text.len() * MAX_UNFOLDED.0 + MAX_UNFOLDED.1,
        }
    }

    /// Text read by itself in the middle of this one. What macros unfold
    /// to there counts here too.
    pub fn within(&self, text: &str) -> Self {
        Self {
            unfolded: self.unfolded,
            most: self.most,
            ..Self::new(text)
        }
    }

    pub fn count_from(&mut self, inner: &Self) {
        self.unfolded = inner.unfolded;
    }

    pub fn next(&mut self) -> Option<char> {
        self.rest.pop()
    }

    pub fn peek(&self) -> Option<char> {
        self.rest.last().copied()
    }

    pub fn take(&mut self, c: char) -> bool {
        let is = self.peek() == Some(c);
        if is {
            self.rest.pop();
        }
        is
    }

    pub fn starts_with(&self, text: &str) -> bool {
        let mut rest = self.rest.iter().rev();
        text.chars().all(|c| rest.next() == Some(&c))
    }

    pub fn push(&mut self, text: &str) {
        self.unfolded += text.len();
        if self.unfolded < self.most {
            self.rest.extend(text.chars().rev());
        }
    }

    /// How much is left, in bytes.
    pub fn left(&self) -> usize {
        self.rest.iter().map(|c| c.len_utf8()).sum()
    }

    pub fn clear(&mut self) {
        self.rest.clear();
    }

    /// Passes over space, but not over the blank line that ends a
    /// paragraph.
    pub fn skip_space(&mut self) {
        let mut lines = 0;
        let mut n = 0;
        for c in self
            .rest
            .iter()
            .rev()
            .take_while(|c| c.is_whitespace() || **c == END)
        {
            lines += usize::from(*c == '\n');
            n += 1;
        }
        if lines < 2 {
            self.rest.truncate(self.rest.len() - n);
        }
    }

    /// The name after a `\`, and the space that ends it.
    pub fn name(&mut self, at_is_letter: bool) -> String {
        let letter = |c: char| c.is_ascii_alphabetic() || (at_is_letter && c == '@');
        let mut out = String::new();
        while let Some(c) = self.peek().filter(|c| letter(*c)) {
            out.push(c);
            self.next();
        }
        if out.is_empty() {
            out.extend(self.next());
        } else {
            self.skip_space();
        }
        out
    }

    /// What TeX sets to a length or a number, such as the `2em` in `=2em`.
    pub fn dimension(&mut self) -> String {
        self.skip_space();
        self.take('=');
        self.skip_space();
        let mut out = String::new();
        while let Some(c) = self
            .peek()
            .filter(|c| c.is_ascii_digit() || ".-".contains(*c))
        {
            out.push(c);
            self.next();
        }
        // A number has no unit, and words may follow it.
        for unit in ["cm", "mm", "in", "pt", "bp", "em"] {
            if self.starts_with(unit) {
                out.push_str(unit);
                unit.chars().for_each(|c| _ = self.take(c));
                break;
            }
        }
        out
    }

    /// What a command takes: a group's inside, or the next single thing.
    pub fn group(&mut self) -> String {
        self.skip_space();
        match self.peek() {
            Some('{') => {
                self.next();
                self.until('}')
            }
            Some('\\') => {
                self.next();
                format!("\\{} ", self.name(false))
            }
            Some('}') | None => String::new(),
            Some(c) => {
                self.next();
                c.to_string()
            }
        }
    }

    /// `[...]`, when it comes next.
    pub fn option(&mut self) -> Option<String> {
        let mut spaces = self.rest.iter().rev();
        let blank = spaces.by_ref().take_while(|c| **c == ' ').count();
        if self.rest.iter().rev().nth(blank) != Some(&'[') {
            return None;
        }
        self.rest.truncate(self.rest.len() - blank - 1);
        Some(self.until(']'))
    }

    /// Up to `close`, past any groups on the way.
    fn until(&mut self, close: char) -> String {
        let mut out = String::new();
        let mut depth = 0;
        while let Some(c) = self.next() {
            match c {
                '\\' => {
                    out.push(c);
                    out.extend(self.next());
                    continue;
                }
                c if c == close && depth == 0 => break,
                '{' => depth += 1,
                '}' if depth == 0 => {
                    // The group around it ends first.
                    self.rest.push(c);
                    break;
                }
                '}' => depth -= 1,
                _ => {}
            }
            out.push(c);
        }
        out
    }

    /// Up to `mark`, whatever stands before it.
    pub fn up_to(&mut self, mark: &str) -> String {
        let mut out = String::new();
        while !self.starts_with(mark) {
            match self.next() {
                Some(c) => out.push(c),
                None => return out,
            }
        }
        for _ in mark.chars() {
            self.next();
        }
        out
    }

    /// The inside of an environment that has just begun.
    pub fn environment(&mut self, name: &str) -> String {
        let (open, close) = (format!("\\begin{{{name}}}"), format!("\\end{{{name}}}"));
        if VERBATIM.contains(&name) {
            return self.up_to(&close);
        }
        let mut depth = 0;
        let mut out = String::new();
        loop {
            if self.starts_with(&close) {
                if depth == 0 {
                    self.up_to(&close);
                    return out;
                }
                depth -= 1;
            } else if self.starts_with(&open) {
                depth += 1;
            }
            match self.next() {
                Some('\\') => {
                    // Both, so that `\\end` is a line break and a word.
                    out.push('\\');
                    out.extend(self.next());
                }
                Some(c) => out.push(c),
                None => return out,
            }
        }
    }
}

/// Splits at `\\` or `&`, but not inside groups or environments.
pub fn split(text: &str, at_rows: bool) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0i32;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let last = out.last_mut().expect("starts with one");
        match c {
            '\\' => {
                let mut name = String::new();
                while let Some(n) = chars.next_if(char::is_ascii_alphabetic) {
                    name.push(n);
                }
                if name.is_empty() {
                    let n = chars.next();
                    if n == Some('\\') && depth == 0 && at_rows {
                        chars.next_if_eq(&'*');
                        if chars.peek() == Some(&'[') {
                            for c in chars.by_ref() {
                                if c == ']' {
                                    break;
                                }
                            }
                        }
                        out.push(String::new());
                        continue;
                    }
                    last.push('\\');
                    last.extend(n);
                    continue;
                }
                if name == "tabularnewline" && depth == 0 && at_rows {
                    out.push(String::new());
                    continue;
                }
                match name.as_str() {
                    "begin" => depth += 1,
                    "end" => depth -= 1,
                    _ => {}
                }
                last.push('\\');
                last.push_str(&name);
            }
            '&' if depth == 0 && !at_rows => out.push(String::new()),
            c => {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                last.push(c);
            }
        }
    }
    out
}

/// `key=value` settings, as options have them.
pub fn settings(text: &str) -> Vec<(String, String)> {
    let (mut depth, mut escaped) = (0, false);
    text.split(|c| {
        match c {
            '{' if !escaped => depth += 1,
            '}' if !escaped => depth -= 1,
            _ => {}
        }
        escaped = c == '\\' && !escaped;
        c == ',' && depth == 0
    })
    .map(|part| {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        let value = value.trim();
        let inside = value.strip_prefix('{').and_then(|v| v.strip_suffix('}'));
        (key.trim().to_string(), inside.unwrap_or(value).to_string())
    })
    .filter(|(key, _)| !key.is_empty())
    .collect()
}

/// How a list counts, from a label such as `(\alph*)`.
pub fn label_form(label: &str) -> Option<Form> {
    const COUNTERS: [(&str, char); 5] = [
        (r"\arabic*", '1'),
        (r"\alph*", 'a'),
        (r"\Alph*", 'A'),
        (r"\roman*", 'i'),
        (r"\Roman*", 'I'),
    ];
    let (before, kind, after) = COUNTERS.iter().find_map(|(name, kind)| {
        let (before, after) = label.split_once(name)?;
        Some((before, *kind, after))
    })?;
    // Those of its section and then its own, as in `\thesection.\arabic*`.
    let over = before.replace([' ', '{', '}'], "");
    let sections = [r"\thesection.", r"\thesubsection.", r"\thesubsubsection."];
    if kind == '1' && sections.contains(&over.as_str()) {
        return Some(Form::new('1', "", ".").clause(true));
    }
    // `\textbf{(\alph*)}` is its brackets and letter, in bold.
    let words = |text: &str| {
        let mut out = String::new();
        let mut command = false;
        for c in text.chars() {
            command = c == '\\' || (command && c.is_ascii_alphabetic());
            if !command && !matches!(c, '{' | '}') {
                out.push(c);
            }
        }
        out
    };
    Some(Form::new(kind, &words(before), &words(after)))
}

/// The same from the short way to say it, such as `(a)` or `i.`.
pub fn short_label(text: &str) -> Option<Form> {
    let signs = ['1', 'a', 'A', 'i', 'I'];
    let at = text.find(|c: char| c.is_alphanumeric())?;
    let kind = text[at..].chars().next().filter(|c| signs.contains(c))?;
    let after = &text[at + 1..];
    (!after.contains(char::is_alphanumeric)).then(|| Form::new(kind, &text[..at], after))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_say_how_a_list_counts() {
        let form = |k, b, a| Some(Form::new(k, b, a));
        assert_eq!(label_form(r"(\alph*)"), form('a', "(", ")"));
        assert_eq!(label_form(r"\textbf{\Roman*.}"), form('I', "", "."));
        assert_eq!(label_form(r"\itshape\arabic*)"), form('1', "", ")"));
        assert_eq!(label_form(r"\textbullet"), None);
        assert_eq!(short_label("(i)"), form('i', "(", ")"));
        assert_eq!(short_label("a)"), form('a', "", ")"));
        assert_eq!(short_label("nosep"), None);
        assert_eq!(short_label("noitemsep"), None);
        assert_eq!(short_label("itemsep"), None);
    }

    #[test]
    fn comments_go_and_verbatim_text_stays() {
        let mut files = Files::new(Path::new("."));
        let text = "a % b\n  c \\% d\n%\n\ne \\verb|%| \\begin{verbatim}\n% f\n\\end{verbatim}";
        assert_eq!(
            files.assemble(text, 0),
            "a c \\% d\n\ne \\verb|%| \\begin{verbatim}\n% f\n\\end{verbatim}"
        );
        files.assemble("\\input{/etc/hostname} \\input{../../LICENSE}", 0);
        assert_eq!(files.missing, ["/etc/hostname", "../../LICENSE"]);
    }

    #[test]
    fn groups_and_environments_nest() {
        let mut input = Input::new(" [a{]}b]{c{d}\\}}e\\begin{x}1\\begin{x}2\\end{x}3\\end{x}4");
        assert_eq!(input.option().as_deref(), Some("a{]}b"));
        assert_eq!(input.group(), "c{d}\\}");
        assert_eq!(input.group(), "e");
        input.up_to("\\begin{x}");
        assert_eq!(input.environment("x"), "1\\begin{x}2\\end{x}3");
        assert_eq!(input.next(), Some('4'));
    }

    #[test]
    fn rows_split_at_the_top_only() {
        assert_eq!(
            split("a\\\\[2pt] {b\\\\c} \\& d", true),
            ["a", " {b\\\\c} \\& d"]
        );
        assert_eq!(split("a & {b&c} & \\&", false), ["a ", " {b&c} ", " \\&"]);
    }
}
