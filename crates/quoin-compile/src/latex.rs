// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! LaTeX (#25), written from Typst's HTML document like the Word writer,
//! so computed text (numbers, footnote marks, the outline) arrives as the
//! reader sees it. Maths comes from Typst's MathML and becomes LaTeX
//! maths, not a picture. Footnotes are LaTeX's own (#241), so it numbers
//! them and puts each at the foot of its page.
//!
//! The result is a .zip with `main.tex` and a `pictures` folder, which
//! Overleaf takes as it is ("Upload project") and any TeX setup can
//! build. It is written for LuaLaTeX or XeLaTeX, since documents are
//! Unicode throughout and fontspec takes that in its stride.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};

use typst::World;
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::colours;
use crate::docx::leads_to;
use crate::dom::{
    Counter, attr, collapse, collect_rows, data_uri, figure_alt, find_title, is_block, lay_cells,
    pixel_size, tag,
};
use crate::drawn;
use crate::equation_numbers;
use crate::index;
use crate::look::Look;
use crate::numbers::Form;
use crate::sizes::{self, Wide};

/// Writes `document` as the bytes of a .zip holding `main.tex` and its pictures.
pub(crate) fn latex(
    document: &HtmlDocument,
    look: &Look,
    world: &dyn World,
) -> Result<Vec<u8>, String> {
    let root = document.root();
    let mut w = Writer {
        title: root
            .children
            .iter()
            .find_map(|c| match c {
                HtmlNode::Element(e) if tag(e) == "head" => find_title(e),
                _ => None,
            })
            .map(|title: String| escape(&title)),
        world: Some(world),
        ..Writer::default()
    };
    w.look_for_notes(root, false);
    w.children(root);
    w.package(attr(root, "lang"), look)
}

#[derive(Default)]
struct Writer<'a> {
    out: String,
    /// Where the fonts are, for drawing pictures LaTeX can't take.
    world: Option<&'a dyn World>,
    /// The document's title, as LaTeX.
    title: Option<String>,
    /// (file name in pictures/, bytes, or None for a stand-in).
    pictures: Vec<(String, Vec<u8>)>,
    /// The alt text of the figure being written, for what is drawn in it.
    figure_alt: Option<String>,
    /// Inside a table cell, where paragraphs must not break the row.
    in_cell: bool,
    /// Inside a heading, bold words or a link, where LaTeX allows no
    /// paragraph to end.
    in_line: bool,
    /// How many numbered lists it is inside.
    numbered: usize,
    /// The footnotes' text, by the id their marks lead to.
    notes: HashMap<&'a str, &'a HtmlElement>,
    /// The first footnote's mark, which says how they count.
    first_mark: Option<String>,
    /// The number of each footnote written so far.
    numbers: HashMap<&'a str, usize>,
    /// Writing a footnote's text.
    in_note: bool,
    /// Writing the contents, which leave out the headings' footnotes.
    in_contents: bool,
    /// Inside a heading, where a command that does more than set words needs
    /// `\protect`.
    in_heading: bool,
    /// Marks for the index in the heading being written, which go after it:
    /// LaTeX would index the contents list too.
    for_index: String,
    /// Inside the document's title, whose footnotes are LaTeX's thanks.
    in_title: bool,
    /// Inside a figure, a table or underlined words, which lose footnotes:
    /// they wait here until after it.
    floating: bool,
    waiting: Vec<(usize, String)>,
    /// The footnotes being written, one inside another.
    writing: Vec<&'a str>,
}

/// Text with LaTeX's special characters made ordinary.
fn standing(side: Option<&str>) -> &'static str {
    match side {
        Some("right") => ">{\\raggedleft\\arraybackslash}",
        Some("center") => ">{\\centering\\arraybackslash}",
        _ => "",
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '$' | '&' | '#' | '%' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\textasciicircum{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            '\u{a0}' => out.push('~'),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// A URL as `\href` takes it: only `%`, `#` and `\` need care.
fn escape_url(url: &str) -> String {
    url.replace('\\', "/")
        .replace('%', "\\%")
        .replace('#', "\\#")
}

/// `words` to go before a closing bracket, which a comment on their last line
/// would hide.
fn closed(words: &str) -> String {
    let words = words.trim();
    let last = words.rsplit('\n').next().unwrap_or("");
    let comment = last
        .match_indices('%')
        .any(|(i, _)| !last[..i].ends_with('\\'));
    format!("{words}{}", if comment { "\n" } else { "" })
}

/// The role of `el`, or of the link that is all a raised mark holds.
fn note_role(el: &HtmlElement) -> Option<&str> {
    attr(el, "role").or_else(|| match &el.children[..] {
        [HtmlNode::Element(a)] if tag(el) == "sup" => attr(a, "role"),
        _ => None,
    })
}

/// The id of the footnote that `el` is a mark of.
fn note_of(el: &HtmlElement) -> Option<&str> {
    leads_to(el).filter(|_| note_role(el) == Some("doc-noteref"))
}

/// A name usable in `\label` and `\hyperref`.
fn label(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '.' | '_'))
        .collect()
}

impl<'a> Writer<'a> {
    fn paragraph_break(&mut self) {
        if self.in_cell {
            // Table cells are paragraph boxes, where \par is allowed anywhere.
            if !self.out.ends_with("\\par ") {
                self.out.push_str("\\par ");
            }
            return;
        }
        let trimmed = self.out.trim_end_matches([' ', '\n']).len();
        self.out.truncate(trimmed);
        if !self.out.is_empty() {
            self.out.push_str("\n\n");
        }
    }

    fn children(&mut self, el: &HtmlElement) {
        for child in &el.children {
            match child {
                HtmlNode::Element(c) if is_block(c) => self.block(c),
                other => self.inline(other),
            }
        }
    }

    fn block(&mut self, el: &HtmlElement) {
        // The footnotes went where their marks are.
        if attr(el, "role") == Some("doc-endnotes") {
            return;
        }
        if attr(el, "role") == Some("doc-toc") && !self.in_contents {
            self.in_contents = true;
            self.block(el);
            self.in_contents = false;
            return;
        }
        let name = tag(el);
        let id = attr(el, "id").map(label).filter(|l| !l.is_empty());
        match name.as_str() {
            "head" => {}
            "h1" => {
                // Typst writes the document's title as <h1>.
                let out = std::mem::take(&mut self.out);
                self.in_title = true;
                self.line(el);
                self.in_title = false;
                self.title = Some(closed(&std::mem::replace(&mut self.out, out)));
                self.paragraph_break();
                self.out.push_str("\\maketitle\n\n");
            }
            "h2" | "h3" | "h4" | "h5" | "h6" => {
                let command = match name.as_str() {
                    "h2" => "section",
                    "h3" => "subsection",
                    "h4" => "subsubsection",
                    "h5" => "paragraph",
                    _ => "subparagraph",
                };
                self.paragraph_break();
                let _ = write!(self.out, "\\{command}{{");
                self.in_heading = true;
                self.line(el);
                self.in_heading = false;
                self.out.push('}');
                if let Some(id) = id {
                    let _ = write!(self.out, "\\label{{{id}}}");
                }
                self.out.push_str(&std::mem::take(&mut self.for_index));
                self.land(self.floating, "\n");
                self.out.push_str("\n\n");
            }
            "p" => {
                self.paragraph_break();
                self.anchor(id);
                self.inlines(el);
                self.paragraph_break();
            }
            "dl" if !self.in_cell => {
                self.paragraph_break();
                self.out.push_str("\\begin{description}\n");
                self.children(el);
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                self.out.push_str("\n\\end{description}");
                self.paragraph_break();
            }
            "dt" if self.in_cell => {
                self.paragraph_break();
                self.out.push_str("\\textbf{");
                self.line(el);
                self.out.push('}');
                self.paragraph_break();
            }
            "dt" => {
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                self.out.push_str("\n\\item[{");
                self.line(el);
                self.out.push_str("}] ");
                self.anchor(id);
            }
            "dd" => {
                self.children(el);
                self.out.push('\n');
            }
            // LaTeX puts the heading above it, and starts a page.
            "div" if index::is_index(el) => {
                let start = self.out.rfind("\\section{").unwrap_or(self.out.len());
                let title = self.out[start..].trim_end().to_owned();
                let (words, id) = match title.strip_prefix("\\section{") {
                    Some(rest) if !rest.contains('\n') => {
                        self.out.truncate(start);
                        let rest = rest.strip_suffix('}').unwrap_or(rest);
                        rest.rsplit_once("}\\label{").unwrap_or((rest, ""))
                    }
                    _ => ("", ""),
                };
                self.paragraph_break();
                let id = (!id.is_empty()).then(|| id.to_owned());
                self.anchor(id);
                let _ = write!(
                    self.out,
                    "\\renewcommand{{\\indexname}}{{{words}}}\n\\printindex"
                );
                self.paragraph_break();
            }
            "ul" | "ol" => {
                let plain = attr(el, "style").is_some_and(|s| s.contains("list-style-type: none"));
                let env = if name == "ol" && !plain {
                    "enumerate"
                } else {
                    "itemize"
                };
                self.paragraph_break();
                self.numbered += usize::from(env == "enumerate");
                let mut counter = Counter::of(el);
                let _ = writeln!(self.out, "\\begin{{{env}}}");
                // LaTeX's own go 1. (a) i. A. down its four levels.
                let levels = [
                    ("i", "1", "."),
                    ("ii", "(a", ")"),
                    ("iii", "i", "."),
                    ("iv", "A", "."),
                ];
                let form = Form::of(el);
                let level = levels
                    .get(self.numbered.wrapping_sub(1))
                    .filter(|_| env == "enumerate")
                    .filter(|(_, own, after)| {
                        format!("{}{}", form.before, form.kind) != *own || form.after != *after
                    });
                if let Some((level, ..)) = level {
                    let command = match form.kind {
                        'a' => "alph",
                        'A' => "Alph",
                        'i' => "roman",
                        'I' => "Roman",
                        _ => "arabic",
                    };
                    let _ = writeln!(
                        self.out,
                        "\\renewcommand{{\\labelenum{level}}}{{{}\\{command}{{enum{level}}}{}}}",
                        escape(&form.before),
                        escape(&form.after),
                    );
                }
                for child in &el.children {
                    if let HtmlNode::Element(li) = child {
                        // LaTeX has four levels.
                        let level = ["i", "ii", "iii", "iv"].get(self.numbered.wrapping_sub(1));
                        if env == "enumerate"
                            && let (Some(number), Some(level)) = (counter.count(li), level)
                        {
                            let _ =
                                write!(self.out, "\\setcounter{{enum{level}}}{{{}}}", number - 1);
                        }
                        // LaTeX has no letter after z, and stops there.
                        let letters = env == "enumerate" && matches!(form.kind, 'a' | 'A');
                        if plain {
                            self.out.push_str("\\item[] ");
                        } else if letters && counter.last() > 26 {
                            let label = escape(&form.letters(counter.last()));
                            let _ = write!(self.out, "\\item[{{{label}}}] ");
                        } else {
                            self.out.push_str("\\item ");
                        }
                        self.anchor(attr(li, "id").map(label));
                        self.children(li);
                        let trimmed = self.out.trim_end().len();
                        self.out.truncate(trimmed);
                        self.out.push('\n');
                    }
                }
                let _ = write!(self.out, "\\end{{{env}}}");
                self.numbered -= usize::from(env == "enumerate");
                self.paragraph_break();
            }
            "table" => {
                self.paragraph_break();
                let outer = std::mem::replace(&mut self.floating, true);
                self.table(el);
                self.land(outer, "\n");
                self.paragraph_break();
            }
            "figure" => {
                self.paragraph_break();
                let outer = std::mem::replace(&mut self.floating, true);
                self.out.push_str("\\begin{figure}[htbp]\n\\centering\n");
                self.anchor(id);
                for child in &el.children {
                    match child {
                        HtmlNode::Element(c) if tag(c) == "figcaption" => {
                            self.out.push_str("\n\\caption*{");
                            self.inlines(c);
                            self.out.push_str("}\n");
                        }
                        HtmlNode::Element(c) if is_block(c) => self.block(c),
                        other => self.inline(other),
                    }
                }
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                self.out.push_str("\n\\end{figure}");
                self.land(outer, "\n");
                self.paragraph_break();
                self.figure_alt = None;
            }
            "blockquote" => {
                self.paragraph_break();
                self.out.push_str("\\begin{quote}\n");
                self.children(el);
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                self.out.push_str("\n\\end{quote}");
                self.paragraph_break();
            }
            "pre" if self.in_cell => {
                // verbatim cannot sit in a table cell, so set the lines in type instead.
                self.paragraph_break();
                let lines: Vec<String> = crate::dom::text_of(el)
                    .trim_end()
                    .lines()
                    .map(|l| escape(l).replace(' ', "~"))
                    .collect();
                let _ = write!(self.out, "{{\\ttfamily {}}}", lines.join("\\par "));
                self.paragraph_break();
            }
            "pre" => {
                self.paragraph_break();
                let text = crate::dom::text_of(el);
                // A verbatim block ends at the first \end{verbatim}; break that one up.
                let text = text.replace("\\end{verbatim}", "\\end {verbatim}");
                let _ = write!(
                    self.out,
                    "\\begin{{verbatim}}\n{}\n\\end{{verbatim}}",
                    text.trim_end()
                );
                self.paragraph_break();
            }
            "div" if crate::laid_out::side(el).is_some() => {
                let env = match crate::laid_out::side(el) {
                    Some("center") => "center",
                    Some("left") => "flushleft",
                    _ => "flushright",
                };
                self.paragraph_break();
                let _ = writeln!(self.out, "\\begin{{{env}}}");
                self.children(el);
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                let _ = write!(self.out, "\n\\end{{{env}}}");
                self.paragraph_break();
            }
            // What a template sets apart, such as the lines of a title page.
            "div" => {
                self.paragraph_break();
                self.anchor(id);
                self.children(el);
                self.paragraph_break();
            }
            "hr" => {
                self.paragraph_break();
                self.out.push_str("\\noindent\\rule{\\linewidth}{0.4pt}");
                self.paragraph_break();
            }
            _ => {
                self.anchor(id);
                self.children(el);
            }
        }
    }

    fn at_line_start(&self) -> bool {
        let line = self.out.rsplit('\n').next().unwrap_or("");
        line.trim().is_empty()
            || line.trim_end().ends_with("\\par")
            || line.trim_end().ends_with("\\item")
    }

    /// A target that links in the document can point to.
    fn anchor(&mut self, id: Option<String>) {
        if let Some(id) = id.filter(|i| !i.is_empty()) {
            let _ = write!(self.out, "\\phantomsection\\label{{{id}}}");
        }
    }

    fn inlines(&mut self, el: &HtmlElement) {
        for child in &el.children {
            self.inline(child);
        }
    }

    fn wrap(&mut self, command: &str, el: &HtmlElement) {
        let _ = write!(self.out, "\\{command}{{");
        self.line(el);
        self.out.push('}');
    }

    /// Words with a line under or through them, which are set in boxes.
    fn line_through(&mut self, command: &str, el: &HtmlElement) {
        let outer = std::mem::replace(&mut self.floating, true);
        self.wrap(command, el);
        self.land(outer, "");
    }

    /// What `el` holds, all on one line.
    fn line(&mut self, el: &HtmlElement) {
        let before = std::mem::replace(&mut self.in_line, true);
        self.inlines(el);
        self.in_line = before;
    }

    fn inline(&mut self, node: &HtmlNode) {
        match node {
            HtmlNode::Tag(_) => {
                if let Some(alt) = figure_alt(node) {
                    self.figure_alt = Some(alt);
                }
            }
            HtmlNode::Text(text, _) => {
                let at_start =
                    self.out.is_empty() || self.out.ends_with('\n') || self.out.ends_with('{');
                let text = collapse(text, at_start);
                self.out.push_str(&escape(&text));
            }
            HtmlNode::Frame(frame) => {
                if let Some(picture) = drawn::drawing(&frame.inner) {
                    let alt = self.figure_alt.clone().unwrap_or_default();
                    self.put_picture(
                        picture.ext,
                        picture.bytes,
                        Wide::Points(picture.width),
                        &alt,
                    );
                }
            }
            HtmlNode::Element(el) => {
                let name = tag(el);
                if let Some(id) = note_of(el) {
                    self.note(id);
                    return;
                }
                if self.in_note && note_role(el) == Some("doc-backlink") {
                    return;
                }
                if let Some(id) = attr(el, "id").map(label) {
                    self.anchor(Some(id));
                }
                match name.as_str() {
                    "strong" | "b" => self.wrap("textbf", el),
                    "em" | "i" => self.wrap("emph", el),
                    "code" | "kbd" | "samp" => self.wrap("texttt", el),
                    "sup" => self.wrap("textsuperscript", el),
                    "sub" => self.wrap("textsubscript", el),
                    "s" | "del" => self.line_through("sout", el),
                    "u" | "ins" => self.line_through("uline", el),
                    "mark" => self.line_through("hl", el),
                    // A line break only means something in the middle of a line.
                    "br" if !self.at_line_start() => self.out.push_str("\\newline "),
                    "br" => {}
                    "img" => self.picture(el),
                    "math" => {
                        let tex = math(el);
                        if attr(el, "display") == Some("block") {
                            // Its own number, as text that names it says.
                            let tag = equation_numbers::of(el)
                                .map(|n| format!(" \\tag*{{{}}}", escape(n)))
                                .unwrap_or_default();
                            let _ = write!(self.out, "\n\\[ {tex}{tag} \\]\n");
                        } else {
                            let _ = write!(self.out, "${tex}$");
                        }
                    }
                    "a" => {
                        let href = attr(el, "href").unwrap_or("");
                        if let Some(target) = href.strip_prefix('#') {
                            let _ = write!(self.out, "\\hyperref[{}]{{", label(target));
                            self.line(el);
                            self.out.push('}');
                        } else if href.contains("://") || href.starts_with("mailto:") {
                            let _ = write!(self.out, "\\href{{{}}}{{", escape_url(href));
                            self.inlines(el);
                            self.out.push('}');
                        } else {
                            self.inlines(el);
                        }
                    }
                    "span" if let Some(entry) = index::entry(el) => {
                        let mark = index::latex_mark(&entry, escape);
                        match (self.in_contents, self.in_heading) {
                            (true, _) => {}
                            (_, true) => self.for_index.push_str(&mark),
                            _ => self.out.push_str(&mark),
                        }
                    }
                    "span" => {
                        let css = attr(el, "style").unwrap_or("");
                        let mut close = 0;
                        let outer = self.floating;
                        if let Some(colour) = colours::of(el) {
                            let colour = colours::digits(colour);
                            let _ = write!(self.out, "\\textcolor[HTML]{{{colour}}}{{");
                            close += 1;
                        }
                        for (needle, command) in [
                            ("underline", "\\uline{"),
                            ("line-through", "\\sout{"),
                            ("font-weight: bold", "\\textbf{"),
                            ("font-weight: 700", "\\textbf{"),
                            ("font-style: italic", "\\textit{"),
                        ] {
                            if css.contains(needle) {
                                self.out.push_str(command);
                                close += 1;
                                self.floating |= !command.starts_with("\\text");
                            }
                        }
                        self.inlines(el);
                        for _ in 0..close {
                            self.out.push('}');
                        }
                        self.land(outer, "");
                    }
                    "div" | "p" if self.in_line => {
                        if !self.out.ends_with(['{', ' ', '\n']) {
                            self.out.push(' ');
                        }
                        self.inlines(el);
                    }
                    _ if is_block(el) => self.block(el),
                    _ => self.inlines(el),
                }
            }
        }
    }

    fn look_for_notes(&mut self, el: &'a HtmlElement, inside: bool) {
        for child in &el.children {
            let HtmlNode::Element(e) = child else {
                continue;
            };
            let inside = inside || attr(e, "role") == Some("doc-endnotes");
            if inside && tag(e) == "li" {
                self.notes.extend(attr(e, "id").map(|id| (id, e)));
            }
            if inside && attr(e, "role") == Some("doc-backlink") && self.first_mark.is_none() {
                self.first_mark = Some(crate::dom::text_of(e).trim().to_owned());
            }
            self.look_for_notes(e, inside);
        }
    }

    /// A footnote where its mark is. A second mark repeats the number.
    fn note(&mut self, id: &str) {
        if self.in_contents {
            return;
        }
        let Some((&id, &el)) = self.notes.get_key_value(id) else {
            return;
        };
        let protect = if self.in_heading || self.floating {
            "\\protect"
        } else {
            ""
        };
        if let Some(n) = self.numbers.get(id) {
            let _ = write!(self.out, "{protect}\\footnotemark[{n}]");
            return;
        }
        // One inside itself has been written as far as it goes.
        if self.writing.contains(&id) {
            return;
        }
        self.writing.push(id);
        let nested = self.in_note;
        let n = self.numbers.len() + 1;
        // LaTeX counts from the start again after the title.
        if !nested && !self.in_title {
            self.numbers.insert(id, n);
        }
        let out = std::mem::take(&mut self.out);
        let cell = std::mem::replace(&mut self.in_cell, true);
        self.in_note = true;
        self.children(el);
        self.in_note = nested;
        self.in_cell = cell;
        self.writing.pop();
        let words = std::mem::replace(&mut self.out, out);
        let words = words.trim();
        let words = words.strip_prefix("\\par").unwrap_or(words);
        let words = closed(words.strip_suffix("\\par").unwrap_or(words));
        if nested {
            // LaTeX has no footnote inside a footnote. Its words go on the
            // line, so none are lost.
            let _ = write!(self.out, " [{words}]");
        } else if self.in_title {
            let _ = write!(self.out, "\\thanks{{{words}}}");
        } else if self.floating {
            let _ = write!(self.out, "{protect}\\footnotemark[{n}]");
            self.waiting.push((n, words));
        } else {
            let _ = write!(self.out, "{protect}\\footnote{{{words}}}");
        }
    }

    /// After a figure, a table or underlined words: the footnotes it held,
    /// each after `apart`, unless it is itself inside another or a heading.
    fn land(&mut self, outer: bool, apart: &str) {
        self.floating = outer;
        if outer || self.in_heading || self.waiting.is_empty() {
            return;
        }
        for (n, words) in std::mem::take(&mut self.waiting) {
            let _ = write!(self.out, "{apart}\\footnotetext[{n}]{{{words}}}");
        }
        // A mark with a number of its own does not count.
        let _ = write!(
            self.out,
            "{apart}\\setcounter{{footnote}}{{{}}}",
            self.numbers.len()
        );
    }

    fn picture(&mut self, el: &HtmlElement) {
        let alt = attr(el, "alt").unwrap_or("");
        match attr(el, "src").and_then(data_uri) {
            // LaTeX takes PNG and JPEG as they are.
            Some((ext @ ("png" | "jpeg"), bytes)) => {
                // 96 pixels to the inch is 0.75 pt a pixel.
                let own = || pixel_size(ext, &bytes).map_or(f64::MAX, |(w, _)| f64::from(w) * 0.75);
                let wide = sizes::wide(el).unwrap_or_else(|| Wide::Points(own()));
                self.put_picture(ext, bytes, wide, alt);
            }
            // Other kinds, such as SVG, are drawn as PNG first.
            _ => match self.world.and_then(|world| drawn::shown(el, world)) {
                Some(picture) if picture.ext == "png" => {
                    let wide = sizes::wide(el).unwrap_or(Wide::Points(picture.width));
                    self.put_picture(picture.ext, picture.bytes, wide, alt);
                }
                // A GIF still needs converting; say so where the picture goes.
                _ => {
                    let _ = write!(self.out, "\\fbox{{\\emph{{Picture: {}}}}}", escape(alt));
                }
            },
        }
    }

    /// Puts a picture in the line, never wider than the text.
    fn put_picture(&mut self, ext: &str, bytes: Vec<u8>, wide: Wide, alt: &str) {
        let n = self.pictures.len() + 1;
        let file = format!("picture{n}.{}", if ext == "jpeg" { "jpg" } else { ext });
        let width = match wide {
            Wide::Share(share) if share < 1.0 => format!("{share:.2}\\linewidth"),
            Wide::Points(points) if points < 400.0 => format!("{points:.1}pt"),
            _ => "\\linewidth".to_owned(),
        };
        // The alt text goes in a comment: graphicx's own alt key is too new for many setups.
        let _ = writeln!(
            self.out,
            "\\includegraphics[width={width}]{{pictures/{file}}}% {}",
            alt.replace(['\n', '\r'], " ")
        );
        self.pictures.push((file, bytes));
    }

    fn table(&mut self, el: &HtmlElement) {
        let mut rows: Vec<Vec<(bool, &HtmlElement)>> = Vec::new();
        collect_rows(el, &mut rows);
        let (columns, rows) = lay_cells(&rows);
        if columns == 0 {
            return;
        }
        // A column stands to one side when all of it does, its heading aside.
        let sides: String = (0..columns)
            .map(|at| {
                let body = rows.iter().filter(|r| !r.iter().all(|c| c.head));
                let mut sides = body
                    .flat_map(|r| r.iter().filter(|c| c.at == at && c.across == 1))
                    .map(|c| crate::laid_out::side(c.cell));
                let side = sides.next().flatten();
                format!("{}X", standing(side.filter(|_| sides.all(|s| s == side))))
            })
            .collect();
        let _ = write!(
            self.out,
            "\\noindent\\begin{{tabularx}}{{\\linewidth}}{{{sides}}}\n\\hline\n"
        );
        let before = std::mem::replace(&mut self.in_cell, true);
        for row in &rows {
            let header = row.iter().all(|c| c.head);
            // The column that has been written, from 1.
            let mut done = 0;
            for c in row {
                // Those before it are under a cell from the row above.
                let next = " & ".repeat(c.at.saturating_sub(done.max(1) - 1));
                self.out.push_str(&next);
                if c.across > 1 {
                    // As wide as the columns it takes, which are all as
                    // wide as each other, so that its words wrap.
                    let _ = write!(
                        self.out,
                        "\\multicolumn{{{0}}}{{{1}p{{\\dimexpr\\linewidth*{0}/{columns}-2\\tabcolsep\\relax}}}}{{",
                        c.across,
                        standing(crate::laid_out::side(c.cell)),
                    );
                }
                if c.head {
                    self.wrap("textbf", c.cell);
                } else {
                    self.children(c.cell);
                }
                if c.across > 1 {
                    self.out.push('}');
                }
                done = c.at + c.across;
            }
            for _ in done.max(1)..columns {
                self.out.push_str(" & ");
            }
            self.out.push_str(" \\\\\n");
            if header {
                self.out.push_str("\\hline\n");
            }
        }
        self.in_cell = before;
        self.out.push_str("\\hline\n\\end{tabularx}");
    }

    fn package(self, lang: Option<&str>, look: &Look) -> Result<Vec<u8>, String> {
        use zip::write::SimpleFileOptions;
        let mut tex = look.in_latex(PREAMBLE);
        if let Some(lang) = lang.and_then(babel_language) {
            let _ = writeln!(tex, "\\usepackage[{lang}]{{babel}}");
        }
        if let Some(title) = &self.title {
            let _ = writeln!(tex, "\\title{{{}}}\n\\author{{}}\n\\date{{}}", title);
        }
        // LaTeX stops with an error past the last letter or symbol, so a
        // document with more footnotes than that has numbers.
        let count = self.numbers.len();
        let counts = match self.first_mark.as_deref() {
            Some("a") if count <= 26 => "alph",
            Some("A") if count <= 26 => "Alph",
            Some("i") => "roman",
            Some("I") => "Roman",
            Some("*") if count <= 9 => "fnsymbol",
            _ => "",
        };
        if !counts.is_empty() {
            let _ = writeln!(
                tex,
                "\\renewcommand{{\\thefootnote}}{{\\{counts}{{footnote}}}}"
            );
        }
        if self.out.contains("\\printindex") {
            tex.push_str(index::LATEX);
        }
        if self.out.contains("\\hl{") {
            tex.push_str(HIGHLIGHT);
        }
        tex.push_str("\n\\begin{document}\n\n");
        tex.push_str(self.out.trim());
        tex.push_str("\n\n\\end{document}\n");

        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        put("main.tex", tex.as_bytes())?;
        for (name, bytes) in &self.pictures {
            put(&format!("pictures/{name}"), bytes)?;
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

/// Babel's name for a language Typst writes as an ISO code, for the
/// common ones; others are left to the default.
fn babel_language(lang: &str) -> Option<&'static str> {
    Some(match lang.split('-').next()? {
        "en" => return None,
        "de" => "ngerman",
        "fr" => "french",
        "es" => "spanish",
        "it" => "italian",
        "nl" => "dutch",
        "pt" => "portuguese",
        "sv" => "swedish",
        "da" => "danish",
        "nb" | "no" => "norsk",
        "fi" => "finnish",
        "pl" => "polish",
        "cs" => "czech",
        _ => return None,
    })
}

const PREAMBLE: &str = r"% Written by Quoin. Build with LuaLaTeX or XeLaTeX (Overleaf: Menu > Compiler).
\documentclass[11pt]{article}
\usepackage{amsmath}
\usepackage{fontspec}
\usepackage{unicode-math}
\usepackage{graphicx}
\usepackage{tabularx}
\usepackage{caption}
\usepackage[normalem]{ulem}
\usepackage{xcolor}
\usepackage[hidelinks]{hyperref}
% Heading numbers come across as text, so LaTeX does not add its own.
\setcounter{secnumdepth}{0}
";

/// Highlighted words, which go on to the next line as underlined ones do.
const HIGHLIGHT: &str = r"\makeatletter
\newcommand{\hl}{\bgroup\markoverwith{\textcolor{yellow}{\rule[-.5ex]{2pt}{2.5ex}}}\ULon}
\makeatother
";

/// MathML, as Typst writes it, as LaTeX maths.
fn math(el: &HtmlElement) -> String {
    let parts: Vec<String> = el
        .children
        .iter()
        .filter_map(|c| match c {
            HtmlNode::Element(e) => Some(math(e)),
            HtmlNode::Text(t, _) if !t.trim().is_empty() => Some(math_text(t)),
            _ => None,
        })
        .collect();
    let arg = |i: usize| parts.get(i).cloned().unwrap_or_default();
    match tag(el).as_str() {
        "mi" => {
            let text = math_text(&inner_text(el));
            if text.chars().count() > 1 && text.chars().all(char::is_alphabetic) {
                format!("\\mathrm{{{text}}}")
            } else {
                text
            }
        }
        "mn" => math_text(&inner_text(el)),
        "mo" => {
            let text = inner_text(el);
            match text.as_str() {
                "min" | "max" | "sup" | "inf" | "lim" | "sin" | "cos" | "tan" | "log" | "ln"
                | "exp" | "det" | "gcd" | "arg" => format!("\\{text} "),
                t if t.chars().count() > 1 && t.chars().all(char::is_alphabetic) => {
                    format!("\\operatorname{{{t}}}")
                }
                t => math_text(t),
            }
        }
        "mtext" | "ms" => format!("\\text{{{}}}", escape(&inner_text(el))),
        "mspace" => {
            let wide = attr(el, "width")
                .and_then(|w| w.trim_end_matches("em").parse::<f64>().ok())
                .unwrap_or(0.0);
            if wide >= 0.9 {
                "\\quad ".into()
            } else {
                "\\, ".into()
            }
        }
        "mfrac" => format!("\\frac{{{}}}{{{}}}", arg(0), arg(1)),
        "msqrt" => format!("\\sqrt{{{}}}", parts.join(" ")),
        "mroot" => format!("\\sqrt[{}]{{{}}}", arg(1), arg(0)),
        "msup" => format!("{{{}}}^{{{}}}", arg(0), arg(1)),
        "msub" => format!("{{{}}}_{{{}}}", arg(0), arg(1)),
        "msubsup" => format!("{{{}}}_{{{}}}^{{{}}}", arg(0), arg(1), arg(2)),
        "munder" => {
            if base_is_operator(el) {
                format!("{}_{{{}}}", arg(0), arg(1))
            } else {
                format!("\\underset{{{}}}{{{}}}", arg(1), arg(0))
            }
        }
        "mover" => {
            if base_is_operator(el) {
                format!("{}^{{{}}}", arg(0), arg(1))
            } else {
                format!("\\overset{{{}}}{{{}}}", arg(1), arg(0))
            }
        }
        "munderover" => {
            if base_is_operator(el) {
                format!("{}_{{{}}}^{{{}}}", arg(0), arg(1), arg(2))
            } else {
                format!(
                    "\\underset{{{}}}{{\\overset{{{}}}{{{}}}}}",
                    arg(1),
                    arg(2),
                    arg(0)
                )
            }
        }
        "mtable" => format!("\\begin{{matrix}} {} \\end{{matrix}}", parts.join(" \\\\ ")),
        "mtr" | "mlabeledtr" => parts.join(" & "),
        "annotation" | "annotation-xml" => String::new(),
        "semantics" => arg(0),
        "mrow" if parts.len() > 1 => format!("{{{}}}", parts.join(" ")),
        _ => parts.join(" "),
    }
}

fn base_is_operator(el: &HtmlElement) -> bool {
    el.children
        .iter()
        .find_map(|c| match c {
            HtmlNode::Element(e) => Some(tag(e) == "mo"),
            _ => None,
        })
        .unwrap_or(false)
}

fn inner_text(el: &HtmlElement) -> String {
    crate::dom::text_of(el).trim().to_owned()
}

/// Text inside maths: Unicode's mathematical italic letters back to plain
/// ones (LaTeX sets them italic itself) and specials escaped.
fn math_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.trim().chars() {
        let u = c as u32;
        let plain = match u {
            0x1D434..=0x1D44D => char::from_u32(u - 0x1D434 + 'A' as u32),
            0x1D44E..=0x1D467 => char::from_u32(u - 0x1D44E + 'a' as u32),
            0x210E => Some('h'),
            0x1D6E2..=0x1D6FA => char::from_u32(u - 0x1D6E2 + 0x391),
            0x1D6FC..=0x1D714 => char::from_u32(u - 0x1D6FC + 0x3B1),
            _ => None,
        };
        match plain.unwrap_or(c) {
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '#' | '$' | '%' | '&' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '\\' => out.push_str("\\backslash "),
            '~' => out.push_str("\\sim "),
            '^' => out.push_str("\\hat{}"),
            '\u{2061}' | '\u{2062}' | '\u{2063}' => {}
            c => out.push(c),
        }
    }
    out
}
