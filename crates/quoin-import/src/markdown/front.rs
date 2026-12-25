// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings that start a Markdown file, in YAML.

/// The parts of YAML front matter a document has a place for.
#[derive(Debug, Default, PartialEq)]
pub(super) struct FrontMatter {
    pub(super) title: Option<String>,
    pub(super) subtitle: Option<String>,
    pub(super) summary: Option<String>,
    pub(super) authors: Vec<String>,
    pub(super) date: Option<String>,
    pub(super) language: Option<String>,
    /// Files of works to cite.
    pub(super) bibliography: Vec<String>,
    /// The file of the citation style.
    pub(super) csl: Option<String>,
    /// Lists every work, cited or not.
    pub(super) cites_all: bool,
    pub(super) numbered: bool,
    pub(super) contents: bool,
    /// How many levels of heading they list.
    pub(super) contents_depth: Option<usize>,
    /// Has settings that only Pandoc, Quarto or R Markdown read.
    pub(super) pandoc: bool,
}

/// What stands after `key:`, without its quotation marks or remark.
fn value(text: &str) -> Option<String> {
    let text = text.trim();
    let quoted = |q: char| {
        let inside = text.strip_prefix(q)?.strip_suffix(q)?;
        Some(match q {
            '"' => inside.replace("\\\"", "\""),
            _ => inside.replace("''", "'"),
        })
    };
    let v = quoted('"')
        .or_else(|| quoted('\''))
        .unwrap_or_else(|| text.split(" #").next().unwrap_or("").trim().to_string());
    (!v.is_empty() && !matches!(v.as_str(), "~" | "null")).then_some(v)
}

/// One value, or a list in square brackets.
fn values(text: &str) -> Vec<String> {
    let text = text.trim();
    match text.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        Some(list) => list.split(',').filter_map(value).collect(),
        None => value(text).into_iter().collect(),
    }
}

fn is_yes(text: &str) -> bool {
    matches!(
        value(text).as_deref(),
        Some("true" | "yes" | "TRUE" | "True")
    )
}

impl FrontMatter {
    /// Reads `key: value` lines, text over several lines, and lists in
    /// either of YAML's two forms. Anything else in the block is for
    /// another program.
    pub(super) fn read(yaml: &str) -> Self {
        let mut out = Self::default();
        let mut key = String::new();
        // How far in the first of the authors is.
        let mut first = None;
        let mut lines = yaml.lines().peekable();
        while let Some(line) = lines.next() {
            let inner = line.trim_start();
            if inner.len() < line.len() || inner.starts_with("- ") {
                let far = line.len() - inner.len();
                let is_item = inner.starts_with("- ");
                match key.as_str() {
                    "author" | "authors" => {
                        out.author(inner, far, *first.get_or_insert((far, is_item)))
                    }
                    _ => out.nested(&key, inner, is_item),
                }
                continue;
            }
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            key = k.trim().to_ascii_lowercase();
            first = None;
            let v = v.trim();
            // Text over the lines below, `|` as they are and `>` as one.
            if v.starts_with(['|', '>']) && v[1..].trim_matches(['-', '+']).is_empty() {
                let kept = v.starts_with('|');
                let mut text = String::new();
                while let Some(line) =
                    lines.next_if(|l| l.trim().is_empty() || l.starts_with([' ', '\t']))
                {
                    let blank = line.trim().is_empty();
                    text.push_str(match (blank, kept) {
                        (true, _) => "\n\n",
                        (false, true) if !text.ends_with("\n\n") => "\n",
                        (false, true) => "",
                        (false, false) => " ",
                    });
                    text.push_str(line.trim());
                }
                out.set(&key, Some(text.trim().to_string()), &text);
            } else {
                out.set(&key, value(v), v);
            }
        }
        out
    }

    /// A line about the authors: `- Ann`, `- name: Ann`, or `name: Ann` on a
    /// line of its own. `far` is how far in it is, and `first` how far the
    /// first of them is and whether it is in a list. What is further in, such
    /// as where they work, has names too.
    fn author(&mut self, inner: &str, far: usize, first: (usize, bool)) {
        let item = inner.strip_prefix("- ").map(str::trim_start);
        let within = match (item, first) {
            (Some(item), (at, true)) if far == at => {
                if !item.contains(": ") && !item.ends_with(':') {
                    self.authors.extend(value(item));
                }
                item
            }
            // Under the words of the item.
            (None, (at, true)) if far == at + 2 => inner,
            (None, (at, false)) if far == at => inner,
            _ => return,
        };
        self.authors
            .extend(within.strip_prefix("name:").and_then(value));
    }

    /// A line inside another setting.
    fn nested(&mut self, key: &str, inner: &str, is_item: bool) {
        let item = inner.strip_prefix("- ").unwrap_or(inner);
        match key {
            "bibliography" if is_item => self.bibliography.extend(value(item)),
            // Quarto and R Markdown set these for each kind of file.
            "format" | "output" => {
                if let Some((k, v)) = inner.split_once(':') {
                    self.look(&k.trim().to_ascii_lowercase(), v);
                }
            }
            _ => {}
        }
    }

    /// `value` is what `v`, as written, says as one value.
    fn set(&mut self, key: &str, value: Option<String>, v: &str) {
        match key {
            "title" => self.title = value,
            "subtitle" => self.subtitle = value,
            "abstract" => self.summary = value,
            "date" => self.date = value,
            "lang" | "language" => self.language = value,
            "author" | "authors" => self.authors.extend(values(v)),
            "bibliography" => {
                self.bibliography.extend(values(v));
                self.pandoc = true;
            }
            "csl" | "citation-style" => self.csl = value,
            "nocite" => self.cites_all = v.contains("@*"),
            "format" | "output" | "documentclass" | "geometry" | "header-includes" => {
                self.pandoc = true;
            }
            _ => self.look(key, v),
        }
    }

    fn look(&mut self, key: &str, v: &str) {
        match key {
            "number-sections" | "number_sections" | "numbersections" => {
                self.numbered |= is_yes(v);
                self.pandoc = true;
            }
            "toc" | "table-of-contents" => {
                self.contents |= is_yes(v);
                self.pandoc = true;
            }
            "toc-depth" | "toc_depth" => {
                self.contents_depth = value(v).and_then(|v| v.parse().ok());
                self.pandoc = true;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter() {
        let f = FrontMatter::read(
            "title: \"A: b\"\nauthor:\n  - Ann Lee\n  - name: Bo\n    email: b@x.org\ndate: 2027-01-04 # draft\nlang: fr\ntags: [x]\n",
        );
        assert_eq!(f.title.as_deref(), Some("A: b"));
        assert_eq!(f.authors, ["Ann Lee", "Bo"]);
        assert_eq!(f.date.as_deref(), Some("2027-01-04"));
        assert_eq!(f.language.as_deref(), Some("fr"));
        assert!(!f.pandoc);
        assert_eq!(FrontMatter::read("authors: [A, 'B']").authors, ["A", "B"]);
    }

    #[test]
    fn pandocs_settings() {
        let f = FrontMatter::read(
            "title: >\n  A long\n  title\nabstract: |\n  One.\n\n  Two, \"three\".\nbibliography:\n  - a.bib\n  - 'b.json'\nformat:\n  html:\n    toc: true\n  pdf:\n    number-sections: true\ncsl: styles/apa.csl\nnocite: |\n  @*\n",
        );
        let authors = FrontMatter::read(
            "author:\n  - name: Ann Lee\n    roles:\n      - writing\n    affiliations:\n      - name: Quay University\n  - email: b@x.org\n    name: Bo\n  - Cy\neditor:\n  - Dee\n",
        );
        assert_eq!(authors.authors, ["Ann Lee", "Bo", "Cy"]);
        let one = FrontMatter::read("author:\n  name: Ann\n  affiliation:\n    name: Quay\n");
        assert_eq!(one.authors, ["Ann"]);
        assert_eq!(f.title.as_deref(), Some("A long title"));
        assert_eq!(f.summary.as_deref(), Some("One.\n\nTwo, \"three\"."));
        assert_eq!(f.bibliography, ["a.bib", "b.json"]);
        assert_eq!(f.csl.as_deref(), Some("styles/apa.csl"));
        assert!(f.contents && f.numbered && f.pandoc && f.cites_all);
    }
}
