//! How the main file sets the whole text (#275): its fonts, size, line
//! spacing and lined-up edges, for the Word and LaTeX exports. What a
//! template sets in a file of its own stays with the pages.

use std::fmt::Write as _;

use quoin_source::{Config, Document, OwnStyle};
use typst::World;

use crate::dom::escape;

/// How far apart lines are in Typst with no space between them, in ems.
const LETTERS: f64 = 0.65;

#[derive(Debug, Default)]
pub(crate) struct Look {
    font: Option<String>,
    heading_font: Option<String>,
    /// In points.
    size: Option<f64>,
    /// From one line to the next, in ems.
    line: Option<f64>,
    justify: bool,
    /// How many the text is in, from 1.
    pub(crate) columns: usize,
    /// Whether the title runs across them.
    pub(crate) title_across: bool,
    /// The lines are numbered.
    pub(crate) lines: bool,
    /// The styles the document made for itself.
    pub(crate) own: Vec<OwnStyle>,
}

/// `value` as a number of `unit`s, where it is one.
fn number(value: Option<String>, unit: &str) -> Option<f64> {
    let n: f64 = value?.trim().strip_suffix(unit)?.trim().parse().ok()?;
    (n.is_finite() && n > 0.0 && n < 200.0).then_some(n)
}

/// A font by its name, and not by other Typst.
fn name(value: Option<String>) -> Option<String> {
    value.filter(|v| {
        !v.is_empty()
            && v.chars()
                .all(|c| c.is_alphanumeric() || " -.'&+".contains(c))
    })
}

/// The beginnings of the names of Word's styles that stay ragged where the
/// rest is justified. LibreOffice squeezes the words of a contents line to
/// fit, and lines of code would be pulled apart.
const ONE_LINE: [&str; 5] = ["TableGrid", "TOC", "CodeBlock", "Header", "Footer"];

impl Look {
    pub(crate) fn of(world: &dyn World) -> Self {
        let source = world.source(world.main());
        let text = source.map_or(String::new(), |s| s.text().to_string());
        Self::read(&text)
    }

    /// How high the text is, in points.
    pub(crate) fn points(&self) -> f64 {
        self.size.unwrap_or(11.0)
    }

    fn read(text: &str) -> Self {
        let document = Document::open(text, Config::default());
        let s = document.doc_settings();
        // One further down is for a part of the document.
        let size = document.argument("text", "size").map(str::to_owned);
        Self {
            font: name(s.font),
            heading_font: name(s.heading_font),
            size: number(size, "pt"),
            line: number(s.leading, "em").map(|l| l + LETTERS),
            justify: s.justify.as_deref() == Some("true"),
            columns: s.columns.and_then(|c| c.parse().ok()).unwrap_or(1),
            title_across: document.title_across(),
            lines: s.lines.is_some(),
            own: Vec::new(),
        }
    }

    /// Word's styles, made to look so.
    pub(crate) fn in_word(&self, styles: &str) -> String {
        let fonts = |f: &str| {
            let f = escape(f);
            format!("<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:cs=\"{f}\"/>")
        };
        let mut out = String::with_capacity(styles.len() + 512);
        for line in styles.split_inclusive('\n') {
            let mut line = line.to_string();
            let heading = ["Heading", "Title", "TOCHeading"]
                .iter()
                .any(|h| line.contains(&format!("w:styleId=\"{h}")));
            if let Some(size) = self.size {
                line = sized(&line, size / 11.0);
            }
            if line.starts_with("<w:docDefaults>") {
                if let Some(f) = &self.font {
                    line = line.replacen("<w:rPr>", &format!("<w:rPr>{}", fonts(f)), 1);
                }
                if let Some(ems) = self.line {
                    // Word counts in 240ths of a line, about 1.17 ems of most fonts.
                    let n = (ems / 1.17 * 240.0).round();
                    line = line.replace("w:line=\"276\"", &format!("w:line=\"{n}\""));
                }
                if self.justify {
                    line = line.replace("</w:pPr>", "<w:jc w:val=\"both\"/></w:pPr>");
                }
            } else if heading {
                if let Some(f) = &self.heading_font {
                    line = line.replacen("<w:rPr>", &format!("<w:rPr>{}", fonts(f)), 1);
                }
                if self.justify {
                    line = line.replace("<w:outlineLvl", "<w:jc w:val=\"left\"/><w:outlineLvl");
                }
            } else if self.justify
                && ONE_LINE
                    .iter()
                    .any(|s| line.contains(&format!("w:styleId=\"{s}")))
            {
                line = line.replacen("</w:pPr>", "<w:jc w:val=\"left\"/></w:pPr>", 1);
            }
            out.push_str(&line);
        }
        out
    }

    /// What LaTeX needs before the text, after its packages. A font that is
    /// not on the computer it is built on would stop it, so each is asked for.
    pub(crate) fn in_latex(&self, preamble: &str) -> String {
        let mut out = match self.size {
            Some(s) if s < 10.5 => preamble.replacen("[11pt]", "[10pt]", 1),
            Some(s) if s >= 11.5 => preamble.replacen("[11pt]", "[12pt]", 1),
            _ => preamble.to_string(),
        };
        if self.columns > 1 {
            // It has no more than two of its own.
            out = out.replacen("pt]{article}", "pt,twocolumn]{article}", 1);
        }
        if self.lines {
            // On the outer side of each of two columns.
            let sides = if self.columns > 1 { "[switch]" } else { "" };
            let _ = writeln!(out, "\\usepackage{sides}{{lineno}}\n\\linenumbers");
        }
        if let Some(f) = &self.font {
            let _ = writeln!(
                out,
                "\\ifPDFTeX\\else\\IfFontExistsTF{{{f}}}{{\\setmainfont{{{f}}}}}{{}}\\fi"
            );
        }
        if let Some(f) = &self.heading_font {
            let _ = writeln!(
                out,
                "\\usepackage{{sectsty}}\n\\ifPDFTeX\\else\\IfFontExistsTF{{{f}}}{{\\newfontfamily\\headingfont{{{f}}}\\allsectionsfont{{\\headingfont}}}}{{}}\\fi"
            );
        }
        if let Some(ems) = self.line {
            let _ = writeln!(out, "\\linespread{{{:.2}}}", ems / 1.2);
        }
        out
    }
}

/// `line` with every size of text in it `by` times what it was.
fn sized(line: &str, by: f64) -> String {
    const SIZE: &str = "<w:sz w:val=\"";
    let mut parts = line.split(SIZE);
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let end = part.find('"').unwrap_or(0);
        let was: f64 = part[..end].parse().unwrap_or(22.0);
        let _ = write!(out, "{SIZE}{}{}", (was * by).round(), &part[end..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &str = "#set text(font: (\"Georgia\", \"Arial\"), size: 12pt)\n#show heading: set text(font: \"Lato\")\n#set par(leading: 1.7em, justify: true)\n\n= One\n";

    #[test]
    fn words_styles_take_the_look() {
        let styles = "<w:docDefaults><w:rPr><w:sz w:val=\"22\"/></w:rPr><w:pPr><w:spacing w:line=\"276\"/></w:pPr>\n<w:style w:styleId=\"Heading1\"><w:pPr><w:outlineLvl/></w:pPr><w:rPr><w:sz w:val=\"36\"/></w:rPr>\n<w:style w:styleId=\"Caption\"><w:pPr></w:pPr><w:rPr><w:sz w:val=\"20\"/></w:rPr>";
        assert_eq!(Look::read("Words.").in_word(styles), styles);
        assert_eq!(
            Look::read(ALL).in_word(styles),
            "<w:docDefaults><w:rPr><w:rFonts w:ascii=\"Georgia\" w:hAnsi=\"Georgia\" w:cs=\"Georgia\"/><w:sz w:val=\"24\"/></w:rPr><w:pPr><w:spacing w:line=\"482\"/><w:jc w:val=\"both\"/></w:pPr>\n<w:style w:styleId=\"Heading1\"><w:pPr><w:jc w:val=\"left\"/><w:outlineLvl/></w:pPr><w:rPr><w:rFonts w:ascii=\"Lato\" w:hAnsi=\"Lato\" w:cs=\"Lato\"/><w:sz w:val=\"39\"/></w:rPr>\n<w:style w:styleId=\"Caption\"><w:pPr></w:pPr><w:rPr><w:sz w:val=\"22\"/></w:rPr>"
        );
    }

    #[test]
    fn a_size_for_a_part_is_not_for_the_whole() {
        let part = Look::read("Words.\n\n#set text(size: 8pt)\n\nAn appendix.\n");
        assert_eq!(part.size, None);
    }

    #[test]
    fn latex_asks_for_a_font_before_it_uses_one() {
        let tex = Look::read(ALL).in_latex("\\documentclass[11pt]{article}\n");
        assert!(tex.starts_with("\\documentclass[12pt]"), "{tex}");
        assert!(
            tex.contains("\\IfFontExistsTF{Georgia}{\\setmainfont{Georgia}}{}"),
            "{tex}"
        );
        assert!(tex.contains("\\linespread{1.96}"), "{tex}");
        // Other Typst, or a name that would be LaTeX, stays out of it.
        for font in ["brand", "\"A}\\\\input{x}\""] {
            let look = Look::read(&format!("#set text(font: {font})\n"));
            let tex = look.in_latex("");
            assert!(!tex.contains("input"), "{tex}");
        }
    }
}
