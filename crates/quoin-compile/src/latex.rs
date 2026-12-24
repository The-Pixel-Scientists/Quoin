// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! LaTeX (#25), written from Typst's HTML document like the Word writer,
//! so computed text (numbers, footnote marks, the outline) arrives as the
//! reader sees it. Maths comes from Typst's MathML and becomes LaTeX
//! maths, not a picture.
//!
//! The result is a .zip with `main.tex` and a `pictures` folder, which
//! Overleaf takes as it is ("Upload project") and any TeX setup can
//! build. It is written for LuaLaTeX or XeLaTeX, since documents are
//! Unicode throughout and fontspec takes that in its stride.

use std::fmt::Write as _;
use std::io::{Cursor, Write};

use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{
    attr, collapse, collect_rows, data_uri, figure_alt, find_title, is_block, pixel_size, tag,
};
use crate::drawn;

/// Writes `document` as the bytes of a .zip holding `main.tex` and its pictures.
pub fn latex(document: &HtmlDocument) -> Result<Vec<u8>, String> {
    let root = document.root();
    let mut w = Writer {
        title: root.children.iter().find_map(|c| match c {
            HtmlNode::Element(e) if tag(e) == "head" => find_title(e),
            _ => None,
        }),
        ..Writer::default()
    };
    w.children(root);
    w.package(attr(root, "lang"))
}

#[derive(Default)]
struct Writer {
    out: String,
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
}

/// Text with LaTeX's special characters made ordinary.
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

/// A name usable in `\label` and `\hyperref`.
fn label(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '.' | '_'))
        .collect()
}

impl Writer {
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
        let name = tag(el);
        let id = attr(el, "id").map(label).filter(|l| !l.is_empty());
        match name.as_str() {
            "head" => {}
            "h1" => {
                // Typst writes the document's title as <h1>.
                if self.title.is_none() {
                    self.title = Some(crate::dom::text_of(el));
                }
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
                self.line(el);
                self.out.push('}');
                if let Some(id) = id {
                    let _ = write!(self.out, "\\label{{{id}}}");
                }
                self.out.push_str("\n\n");
            }
            "p" | "dt" | "dd" => {
                self.paragraph_break();
                self.anchor(id);
                self.inlines(el);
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
                let _ = writeln!(self.out, "\\begin{{{env}}}");
                for child in &el.children {
                    if let HtmlNode::Element(li) = child {
                        self.out
                            .push_str(if plain { "\\item[] " } else { "\\item " });
                        self.anchor(attr(li, "id").map(label));
                        self.children(li);
                        let trimmed = self.out.trim_end().len();
                        self.out.truncate(trimmed);
                        self.out.push('\n');
                    }
                }
                let _ = write!(self.out, "\\end{{{env}}}");
                self.paragraph_break();
            }
            "table" => {
                self.paragraph_break();
                self.table(el);
                self.paragraph_break();
            }
            "figure" => {
                self.paragraph_break();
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
                    self.put_picture(picture.ext, picture.bytes, picture.width, &alt);
                }
            }
            HtmlNode::Element(el) => {
                let name = tag(el);
                if let Some(id) = attr(el, "id").map(label) {
                    self.anchor(Some(id));
                }
                match name.as_str() {
                    "strong" | "b" => self.wrap("textbf", el),
                    "em" | "i" => self.wrap("emph", el),
                    "code" | "kbd" | "samp" => self.wrap("texttt", el),
                    "sup" => self.wrap("textsuperscript", el),
                    "sub" => self.wrap("textsubscript", el),
                    "s" | "del" => self.wrap("sout", el),
                    "u" | "ins" => self.wrap("uline", el),
                    // A line break only means something in the middle of a line.
                    "br" if !self.at_line_start() => self.out.push_str("\\newline "),
                    "br" => {}
                    "img" => self.picture(el),
                    "math" => {
                        let tex = math(el);
                        if attr(el, "display") == Some("block") {
                            let _ = write!(self.out, "\n\\[ {tex} \\]\n");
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
                    "span" => {
                        let css = attr(el, "style").unwrap_or("");
                        let mut close = 0;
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
                            }
                        }
                        self.inlines(el);
                        for _ in 0..close {
                            self.out.push('}');
                        }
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

    fn picture(&mut self, el: &HtmlElement) {
        let alt = attr(el, "alt").unwrap_or("");
        match attr(el, "src").and_then(data_uri) {
            // LaTeX takes PNG and JPEG as they are.
            Some((ext @ ("png" | "jpeg"), bytes)) => {
                // 96 pixels to the inch is 0.75 pt a pixel.
                let width = pixel_size(ext, &bytes).map_or(f64::MAX, |(w, _)| f64::from(w) * 0.75);
                self.put_picture(ext, bytes, width, alt);
            }
            _ => {
                // SVG and GIF need converting first; say so where the picture goes.
                let _ = write!(self.out, "\\fbox{{\\emph{{Picture: {}}}}}", escape(alt));
            }
        }
    }

    /// Puts a picture `width` points wide in the line, never wider than the text.
    fn put_picture(&mut self, ext: &str, bytes: Vec<u8>, width: f64, alt: &str) {
        let n = self.pictures.len() + 1;
        let file = format!("picture{n}.{}", if ext == "jpeg" { "jpg" } else { ext });
        let width = if width < 400.0 {
            format!("{width:.1}pt")
        } else {
            "\\linewidth".to_owned()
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
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let _ = write!(
            self.out,
            "\\noindent\\begin{{tabularx}}{{\\linewidth}}{{{}}}\n\\hline\n",
            "X".repeat(columns)
        );
        let before = std::mem::replace(&mut self.in_cell, true);
        for row in &rows {
            let header = row.iter().all(|(h, _)| *h);
            for (i, (head, cell)) in row.iter().enumerate() {
                if i > 0 {
                    self.out.push_str(" & ");
                }
                if *head {
                    self.wrap("textbf", cell);
                } else {
                    self.children(cell);
                }
            }
            for _ in row.len()..columns {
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

    fn package(self, lang: Option<&str>) -> Result<Vec<u8>, String> {
        use zip::write::SimpleFileOptions;
        let mut tex = String::from(PREAMBLE);
        if let Some(lang) = lang.and_then(babel_language) {
            let _ = writeln!(tex, "\\usepackage[{lang}]{{babel}}");
        }
        if let Some(title) = &self.title {
            let _ = writeln!(
                tex,
                "\\title{{{}}}\n\\author{{}}\n\\date{{}}",
                escape(title)
            );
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
\usepackage[hidelinks]{hyperref}
% Heading numbers come across as text, so LaTeX does not add its own.
\setcounter{secnumdepth}{0}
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
