//! How the main file sets the whole text (#275): its fonts, size, line
//! spacing and lined-up edges, for the Word and LaTeX exports. What a
//! template does is in `dress.rs`.

use std::fmt::Write as _;

use quoin_source::{Config, Document, OwnStyle};
use typst::World;
use typst_layout::PagedDocument;

use crate::dom::escape;
use crate::dress::{Dress, Letters, Part, Sheet};

/// How far apart lines are in Typst with no space between them, in ems.
const LETTERS: f64 = 0.65;

/// The font that Typst takes where none is asked for. Word and LaTeX have
/// one of their own for that.
pub(crate) const DEFAULT: &str = "Libertinus Serif";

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
    /// What a template does with all of it.
    dress: Option<Dress>,
}

/// `value` as a number of `unit`s, where it is one.
fn number(value: Option<String>, unit: &str) -> Option<f64> {
    let n: f64 = value?.trim().strip_suffix(unit)?.trim().parse().ok()?;
    (n.is_finite() && n > 0.0 && n < 200.0).then_some(n)
}

/// A font seen on the pages, among `words` in another. Where they have
/// Typst's own, nobody chose it.
fn seen(font: String, words: Option<&str>) -> Option<String> {
    name(Some(font)).filter(|f| f != DEFAULT || words.is_some())
}

/// A font by its name, and not by other Typst.
pub(crate) fn name(value: Option<String>) -> Option<String> {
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
    /// The look of `world`'s document, as it was last `drawn`.
    pub(crate) fn of(world: &dyn World, drawn: Option<&PagedDocument>) -> Self {
        let source = world.source(world.main());
        let text = source.map_or(String::new(), |s| s.text().to_string());
        let mut look = Self::read(&text);
        let Some(dress) = Dress::of(world, drawn) else {
            return look;
        };
        // The template has the last word.
        if let Some(words) = dress.letters(Part::Words) {
            look.font = seen(words.font, None);
            look.size = Some(words.size);
        }
        if let Some(heading) = dress.letters(Part::Heading(1)) {
            look.heading_font = seen(heading.font, look.font.as_deref());
        }
        if let Some(sheet) = &dress.sheet {
            look.columns = sheet.columns;
            look.justify = sheet.justify;
            look.line = sheet.leading.map(|l| l + LETTERS).or(look.line);
        }
        look.dress = Some(dress);
        look
    }

    /// Whether a template has a say in it.
    pub(crate) fn is_dressed(&self) -> bool {
        self.dress.is_some()
    }

    /// What the document's template says of its pages.
    pub(crate) fn sheet(&self) -> Option<&Sheet> {
        self.dress.as_ref()?.sheet.as_ref()
    }

    /// The font of the text, where one was chosen.
    pub(crate) fn font(&self) -> Option<&str> {
        self.font.as_deref()
    }

    /// The font of the headings, where it is another.
    pub(crate) fn heading_font(&self) -> Option<&str> {
        self.heading_font.as_deref()
    }

    pub(crate) fn letters(&self, part: Part) -> Option<Letters> {
        self.dress.as_ref()?.letters(part)
    }

    /// Every font there is, and whether it has italics in it.
    pub(crate) fn fonts(&self) -> Vec<(String, bool)> {
        let headings = [Part::Title, Part::Caption, Part::Heading(1)];
        let headings = headings.into_iter().filter_map(|p| self.letters(p));
        let headings = headings.map(|l| (l.font, l.italic));
        let own = self.heading_font.iter().map(|f| (f.clone(), false));
        let words = self.font.iter().map(|f| (f.clone(), true));
        words.chain(own).chain(headings).collect()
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
            dress: None,
        }
    }

    /// Word's styles, made to look so.
    pub(crate) fn in_word(&self, styles: &str) -> String {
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
            out.push_str(&self.worn(line));
        }
        out
    }

    /// A line of Word's styles in the template's letters, colours and lines.
    fn worn(&self, line: String) -> String {
        let style = line.split("w:styleId=\"").nth(1);
        let part = match style.and_then(|s| s.split('"').next()) {
            None if line.starts_with("<w:docDefaults>") => Part::Words,
            Some("Title") => Part::Title,
            Some("TOCHeading") => Part::Heading(1),
            Some("Caption") => Part::Caption,
            Some("Hyperlink") => {
                let accent = self.sheet().and_then(|s| s.accent);
                return match accent {
                    Some(colour) => line.replace("0563C1", &colour.digits()),
                    None => line,
                };
            }
            Some("TableGrid") => {
                let lines = self.sheet().and_then(|s| s.lines.as_ref());
                return match lines {
                    Some(lines) => table_lines(&line, lines),
                    None => line,
                };
            }
            Some(name) => match name.strip_prefix("Heading").map(str::parse) {
                Some(Ok(level)) => Part::Heading(level),
                _ => return line,
            },
            None => return line,
        };
        let Some(letters) = self.letters(part) else {
            return line;
        };
        if part == Part::Words {
            // Its font and size are there already.
            let line = match letters.colour {
                Some(colour) => {
                    let colour = format!("<w:color w:val=\"{}\"/><w:sz ", colour.digits());
                    line.replacen("<w:sz ", &colour, 1)
                }
                None => line,
            };
            // As much as the templates' kit puts there, where nothing says.
            let own = self.sheet().map(|s| s.spacing);
            let after = match own {
                Some(own) => own.unwrap_or(0.55 * letters.size) * 20.0,
                None => 160.0 * letters.size / 11.0,
            };
            let after = after.round();
            return line.replace("w:after=\"160\"", &format!("w:after=\"{after}\""));
        }
        let Some((before, rest)) = line.split_once("<w:rPr>") else {
            return line;
        };
        let after = rest.split_once("</w:rPr>").map_or("", |(_, after)| after);
        let mut run = String::new();
        if let Some(font) = seen(letters.font, self.font.as_deref()) {
            run.push_str(&fonts(&font));
        }
        for (on, tag) in [(letters.bold, "<w:b/>"), (letters.italic, "<w:i/>")] {
            run.push_str(if on { tag } else { "" });
        }
        if let Some(colour) = letters.colour {
            let _ = write!(run, "<w:color w:val=\"{}\"/>", colour.digits());
        }
        let _ = write!(run, "<w:sz w:val=\"{}\"/>", (letters.size * 2.0).round());
        // One of two lines has them close, however far apart those of the
        // text are.
        let close = "w:line=\"240\" w:lineRule=\"auto\"/>";
        let before = match before.split_once("<w:spacing w:before=\"360\"/>") {
            Some((a, b)) => format!("{a}<w:spacing w:before=\"360\" {close}{b}"),
            None if part == Part::Title => format!("{before}<w:pPr><w:spacing {close}</w:pPr>"),
            None => before.to_owned(),
        };
        format!("{before}<w:rPr>{run}</w:rPr>{after}")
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
        if let Some(sheet) = self.sheet() {
            let paper = match sheet.paper.as_str() {
                "us-letter" => "letterpaper,",
                "us-legal" => "legalpaper,",
                "a3" => "a3paper,",
                "a4" => "a4paper,",
                "a5" => "a5paper,",
                _ => "",
            };
            let [top, right, bottom, left] = sheet.margins;
            let _ = writeln!(
                out,
                "\\usepackage[{paper}top={top:.0}mm,right={right:.0}mm,bottom={bottom:.0}mm,left={left:.0}mm,columnsep={:.0}mm]{{geometry}}",
                sheet.gutter
            );
            if !sheet.numbers {
                out.push_str("\\pagenumbering{gobble}\n");
            }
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
        let colour = self.letters(Part::Heading(1)).and_then(|l| l.colour);
        let colour = colour.map(|c| {
            let digits = c.digits();
            let _ = writeln!(out, "\\definecolor{{headings}}{{HTML}}{{{digits}}}");
            "\\color{headings}"
        });
        let colour = colour.unwrap_or_default();
        if !colour.is_empty() || self.heading_font.is_some() {
            out.push_str("\\usepackage{sectsty}\n");
        }
        if !colour.is_empty() {
            let _ = writeln!(out, "\\allsectionsfont{{{colour}}}");
        }
        if let Some(f) = &self.heading_font {
            let _ = writeln!(
                out,
                "\\ifPDFTeX\\else\\IfFontExistsTF{{{f}}}{{\\newfontfamily\\headingfont{{{f}}}\\allsectionsfont{{{colour}\\headingfont}}}}{{}}\\fi"
            );
        }
        if let Some(ems) = self.line {
            let _ = writeln!(out, "\\linespread{{{:.2}}}", ems / 1.2);
        }
        out
    }
}

/// The font `name`, as Word sets it.
pub(crate) fn fonts(name: &str) -> String {
    let f = escape(name);
    format!("<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:cs=\"{f}\"/>")
}

/// The style of Word's tables with a template's lines: a dark one over the
/// table and one under its header, thin ones between its rows, and none
/// down it.
fn table_lines(style: &str, [dark, thin]: &[String; 2]) -> String {
    let Some((before, rest)) = style.split_once("<w:tblBorders>") else {
        return style.to_owned();
    };
    let after = rest.split_once("</w:tblBorders>").map_or("", |(_, a)| a);
    let line = |side: &str, size: usize, colour: &str| {
        format!("<w:{side} w:val=\"single\" w:sz=\"{size}\" w:space=\"0\" w:color=\"{colour}\"/>")
    };
    let sides = line("top", 6, dark) + &line("bottom", 4, thin) + &line("insideH", 4, thin);
    let header = line("bottom", 6, dark);
    let first = format!(
        "<w:tblStylePr w:type=\"firstRow\"><w:tblPr/><w:tcPr><w:tcBorders>{header}</w:tcBorders></w:tcPr></w:tblStylePr>"
    );
    let after = after.replacen("</w:style>", &format!("{first}</w:style>"), 1);
    format!("{before}<w:tblBorders>{sides}</w:tblBorders>{after}")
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
