// SPDX-License-Identifier: AGPL-3.0-or-later
//! The index (#307) in Word and in LaTeX, which both make one of their own
//! from words marked where they stand. `quoin-index.typ` says in the HTML
//! which those are, and in the pages which numbers each word has.

use std::fmt::Write as _;

use typst::foundations::{Label, Selector, Value};
use typst::introspection::MetadataElem;
use typst::utils::PicoStr;
use typst_html::HtmlElement;
use typst_layout::PagedDocument;

use crate::docx::Writer;
use crate::docx_contents::{FIELD_END, field_start};
use crate::dom::{attr, escape};

/// A line of an index as the pages have it: whether it is under another, its
/// word and its pages.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    under: bool,
    word: String,
    pages: String,
}

/// The lines of each index in `drawn`, in order.
pub(crate) fn lines(drawn: Option<&PagedDocument>) -> Vec<Vec<Line>> {
    let (Some(document), Some(label)) = (drawn, Label::new(PicoStr::intern("quoin-index-lines")))
    else {
        return Vec::new();
    };
    let found = document
        .introspector()
        .elements()
        .query(&Selector::Label(label));
    let line = |value: &Value| {
        let Value::Array(parts) = value else {
            return None;
        };
        match parts.as_slice() {
            [Value::Int(level), Value::Str(word), Value::Str(pages)] => Some(Line {
                under: *level > 0,
                word: word.to_string(),
                pages: pages.to_string(),
            }),
            _ => None,
        }
    };
    found
        .iter()
        .filter_map(|el| match &el.to_packed::<MetadataElem>()?.value {
            Value::Array(all) => Some(all.iter().filter_map(line).collect()),
            _ => Some(Vec::new()),
        })
        .collect()
}

/// The entry that `el` marks its place for: a word, or a word and the one
/// that goes under it.
pub(crate) fn entry(el: &HtmlElement) -> Option<Vec<String>> {
    let entry = attr(el, "data-entry").filter(|_| attr(el, "class") == Some("quoin-index"))?;
    serde_json::from_str(entry).ok()
}

/// Whether `el` is the index.
pub(crate) fn is_index(el: &HtmlElement) -> bool {
    attr(el, "role") == Some("doc-index") && attr(el, "data-columns").is_some()
}

/// Word's field for a mark, which it hides.
pub(crate) fn word_mark(entry: &[String]) -> String {
    let said: Vec<String> = entry
        .iter()
        .map(|w| {
            w.replace('\\', "\\\\")
                .replace(':', "\\:")
                .replace('"', "\\\"")
        })
        .collect();
    let run = |inside: &str| format!("<w:r><w:rPr><w:vanish/></w:rPr>{inside}</w:r>");
    [
        run("<w:fldChar w:fldCharType=\"begin\"/>"),
        run(&format!(
            "<w:instrText xml:space=\"preserve\"> XE \"{}\" </w:instrText>",
            escape(&said.join(":"))
        )),
        run("<w:fldChar w:fldCharType=\"end\"/>"),
    ]
    .concat()
}

/// LaTeX's mark. `!`, `@` and `|` say something there unless `"` goes first,
/// and accents sort with the letters they are on only when told to.
pub(crate) fn latex_mark(entry: &[String], escape: fn(&str) -> String) -> String {
    let said: Vec<String> = entry
        .iter()
        .map(|word| {
            let quote = |text: String| {
                let mut out = String::new();
                for c in text.chars() {
                    if matches!(c, '!' | '@' | '|' | '"') {
                        out.push('"');
                    }
                    out.push(c);
                }
                out
            };
            let key: String = word.to_lowercase().chars().map(without_accent).collect();
            let word = quote(escape(word));
            match key.is_ascii() && key.chars().all(|c| c.is_alphanumeric() || c == ' ') {
                true if key != word => format!("{key}@{word}"),
                _ => word,
            }
        })
        .collect();
    format!("\\index{{{}}}", said.join("!"))
}

/// The letter that an accented one of the languages of western Europe sorts
/// with.
fn without_accent(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' | 'ø' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ŵ' => 'w',
        _ => c,
    }
}

/// What LaTeX needs to make one.
pub(crate) const LATEX: &str = "\\usepackage{makeidx}\n\\makeindex\n";

impl Writer<'_> {
    /// Writes the index as a field that Word can bring up to date, with the
    /// lines and pages it has now. Answers false when nothing is known of
    /// those, and it is left to be written as it comes.
    pub(crate) fn index(&mut self, el: &HtmlElement) -> bool {
        let Some(lines) = (!self.indexes.is_empty()).then(|| self.indexes.remove(0)) else {
            return false;
        };
        if lines.is_empty() {
            return false;
        }
        self.finish_paragraph();
        let columns = attr(el, "data-columns").and_then(|c| c.parse::<u8>().ok());
        let columns = columns.filter(|c| (2..=4).contains(c));
        let columns = columns.map_or(String::new(), |c| format!(" \\c &quot;{c}&quot;"));
        let open = field_start(&format!("INDEX \\e &quot;, &quot;{columns}"));
        let last = lines.len() - 1;
        for (i, line) in lines.iter().enumerate() {
            self.start_paragraph(Some(if line.under { "Index2" } else { "Index1" }));
            let mut words = line.word.clone();
            if !line.pages.is_empty() {
                let _ = write!(words, ", {}", line.pages);
            }
            let p = self.paragraph();
            if i == 0 {
                p.xml.push_str(&open);
            }
            let _ = write!(
                p.xml,
                "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                escape(&words)
            );
            if i == last {
                p.xml.push_str(FIELD_END);
            }
            self.finish_paragraph();
        }
        true
    }
}
