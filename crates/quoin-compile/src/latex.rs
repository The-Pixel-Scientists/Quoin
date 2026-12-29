// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! LaTeX (#25), written from Typst's HTML document like the Word writer,
//! so computed text arrives as the reader sees it. Maths comes from Typst's
//! MathML and becomes LaTeX maths, not a picture. What LaTeX can do itself is
//! left to it: footnotes (#241), the numbers of headings, figures and
//! equations with the lists of them (`latex_numbers`), and citations
//! (`latex_cites`).
//!
//! The result is a .zip with `main.tex` and a `pictures` folder, which
//! Overleaf takes as it is ("Upload project") and any TeX setup can
//! build. That can be pdfLaTeX, which Overleaf and most journals start with:
//! signs it has no letter for are written by name. Only a document in another
//! script, such as Greek or Chinese, needs LuaLaTeX or XeLaTeX.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};

use quoin_source::{NextPage, StyleLook};
use typst::model::{Document as _, DocumentInfo};
use typst::{Library, World};
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::across;
use crate::boxes;
use crate::colours::{self, Size};
use crate::docx::leads_to;
use crate::docx_contents;
use crate::dom::{
    Counter, attr, collapse, collect_rows, contains, data_uri, ends_in_words, figure_alt,
    find_title, is_block, is_on_its_own, lay_cells, pixel_size, tag, text_of, words_of,
};
use crate::drawn;
use crate::equation_numbers;
use crate::front;
use crate::index;
use crate::laid_out;
use crate::latex_cites::{self, Works};
use crate::latex_edges::{self, Edges};
use crate::latex_maths::{self, math};
use crate::latex_numbers::{Counts, HEADINGS, List};
use crate::latex_scripts;
use crate::latex_tables;
use crate::look::Look;
use crate::numbers::Form;
use crate::own_styles;
use crate::page_refs;
use crate::rules;
use crate::sizes::{self, Wide};
use crate::spaces;
use crate::table_look;
use crate::turns::{self, Count, Turn};

/// Typst's library for a LaTeX file.
pub(crate) fn library(row: Option<usize>) -> Library {
    let mut library = crate::html_library(None, row);
    crate::docx_cites::keep(&mut library);
    turns::keep(&mut library);
    library
}

/// Goes on to a page with an odd or an even number, from the top of one.
const ODD_PAGE: &str = "\\ifodd\\value{page}\\else\\mbox{}\\clearpage\\fi\n";
const EVEN_PAGE: &str = "\\ifodd\\value{page}\\mbox{}\\clearpage\\fi\n";

/// An empty box to tick.
const BOX: &str = "$\\square$";

/// Has what points to an item in a list say the numbers of those around it
/// too, as they show there: 2(a).
const WHOLE_NUMBERS: &str = r"\makeatletter
\renewcommand{\p@enumii}{\labelenumi}
\renewcommand{\p@enumiii}{\p@enumii\labelenumii}
\renewcommand{\p@enumiv}{\p@enumiii\labelenumiii}
\makeatother
";

/// Whether `before` ends with the start of an item, with none of its words.
fn starts_item(before: &str) -> bool {
    let before = before.trim_end();
    let label = |sign: &str| before.ends_with(&format!("{sign}]"));
    before.ends_with("\\item") || before.ends_with("\\item[]") || label(BOX)
}

/// Writes `document` as the bytes of a .zip holding `main.tex` and its pictures.
pub(crate) fn latex(
    document: &HtmlDocument,
    (look, mark, edges): (&Look, &str, Edges),
    world: &dyn World,
) -> Result<Vec<u8>, String> {
    let root = document.root();
    let works = Works::of(document, world);
    let lang = attr(root, "lang");
    let mut w = Writer {
        counts: Counts::of(document, works.is_some()),
        works,
        english: lang.is_none_or(|l| l.starts_with("en")),
        rtl: attr(root, "dir") == Some("rtl"),
        title: root
            .children
            .iter()
            .find_map(|c| match c {
                HtmlNode::Element(e) if tag(e) == "head" => find_title(e),
                _ => None,
            })
            .map(|title: String| escape(&title)),
        world: Some(world),
        mark: mark.to_owned(),
        title_side: look.title_side.as_deref(),
        figures: [edges.look.unwrap_or("arabic"); 2],
        edges,
        sure_room: SURE_ROOM,
        all_in_columns: look.columns > 1,
        indented: look.is_indented() && !look.all_indented,
        all_indented: look.all_indented,
        spaced: look.between() > 0.0,
        ..Writer::default()
    };
    w.look_for_notes(root, false);
    w.children(root);
    w.lie(false);
    w.package(lang, look, document.info())
}

#[derive(Default)]
struct Writer<'a> {
    out: String,
    /// What LaTeX counts for itself.
    counts: Counts<'a>,
    /// The works it cites, when LaTeX is to list them.
    works: Option<Works>,
    /// LaTeX's own words, such as "Figure", are in English.
    english: bool,
    /// The lines start at the right.
    rtl: bool,
    /// The words across every page, and what else runs along them.
    mark: String,
    edges: Edges,
    /// How many letters of the words that come next are a number that LaTeX
    /// writes.
    swallow: usize,
    /// The last heading: where it starts and ends in `out`, its words and its
    /// id.
    heading: Option<(usize, usize, String, Option<String>)>,
    /// What stands between the number of a caption and its words.
    after_number: Option<char>,
    /// Inside a figure.
    in_figure: bool,
    /// As many points as a picture can surely be wide where it goes.
    sure_room: f64,
    /// Where the fonts are, for drawing pictures LaTeX can't take.
    world: Option<&'a dyn World>,
    /// The document's title, as LaTeX.
    title: Option<String>,
    /// In bold words.
    bold: bool,
    /// LaTeX writes the title.
    titled: bool,
    /// Its authors, each as LaTeX, and its date, where a template has
    /// places for them.
    authors: Vec<String>,
    date: String,
    /// Inside the abstract.
    in_abstract: bool,
    /// (file name in pictures/, bytes, or None for a stand-in).
    pictures: Vec<(String, Vec<u8>)>,
    /// The alt text of the figure being written, for what is drawn in it.
    figure_alt: Option<String>,
    /// Inside a table cell, where paragraphs must not break the row.
    in_cell: bool,
    /// Where what the cell of a table holds starts in `out`.
    cell_starts: usize,
    /// Inside a heading, bold words or a link, where LaTeX allows no
    /// paragraph to end.
    in_line: bool,
    /// How many numbered lists it is inside.
    numbered: usize,
    /// The footnotes' text, by the id their marks lead to.
    notes: HashMap<&'a str, &'a HtmlElement>,
    /// The first footnote's mark, which says how they count.
    first_mark: Option<String>,
    /// How much further in the lines after the first of a paragraph are.
    hang: Option<f64>,
    /// Where the words of the last one that hangs start in what is written.
    hung_from: usize,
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
    /// Babel's names for the languages that some of the words are said to be in.
    spoken: Vec<&'static str>,
    /// Where the document has its title, if not where lines start.
    title_side: Option<&'a str>,
    /// Inside the document's title, whose footnotes are LaTeX's thanks.
    in_title: bool,
    /// Each style of the document's own that is round something, with the
    /// environment that draws it (#454).
    own_boxes: Vec<(String, String)>,
    /// In one of those, which takes nothing that floats.
    in_own_box: bool,
    /// Whether this is kept on one page (issue #455), where nothing floats.
    kept: bool,
    keeps: bool,
    /// All of it is in columns, which a class can do.
    all_in_columns: bool,
    /// In a part of the page in columns (issue #501).
    in_columns: bool,
    /// In words set in the middle or to one side, where nothing lines up.
    to_a_side: Option<&'static str>,
    /// In a table's cell whose words are in its middle or at its right.
    cell_to_a_side: bool,
    /// Inside a figure, a table or underlined words, which lose footnotes:
    /// they wait here until after it.
    floating: bool,
    waiting: Vec<(usize, String)>,
    /// The footnotes being written, one inside another.
    writing: Vec<&'a str>,
    /// Whether the pages lie on their side now, and outside the chapter that
    /// is being written.
    sideways: [bool; 2],
    /// How the numbers of the pages look here, and in the main file.
    figures: [&'static str; 2],
    /// Whether the first line of a paragraph after another starts further in,
    /// and where the last paragraph ended in `out`.
    indented: bool,
    /// Whether every one starts further in, but for words in a block (#551).
    all_indented: bool,
    /// Whether there is space between two paragraphs.
    spaced: bool,
    flowed: Option<usize>,
}

/// How many times as large as the text its largest letters are in `tex`, where
/// some are larger.
fn largest(tex: &str) -> Option<f64> {
    let shares = tex.split("\\sized{").skip(1);
    let shares = shares.filter_map(|s| s.split('}').next()?.parse::<f64>().ok());
    shares.reduce(f64::max).filter(|s| *s > 1.1)
}

/// Has what follows start at the next stop, with the package `tabto`.
const TO_STOP: &str = "\\tab{}";
/// Keeps what is in it on one page, by starting the next where it would not
/// fit on this one. What is higher than a page goes on over the pages.
const ONE_PAGE: &str = r"\newsavebox{\onepagebox}
\newlength{\onepageheight}
\newlength{\onepagedepth}
\newenvironment{onepage}{\par\setbox\onepagebox=\vbox\bgroup}{\par\egroup
  \onepagedepth=\dp\onepagebox
  \onepageheight=\dimexpr\ht\onepagebox+\dp\onepagebox+\baselineskip\relax
  \penalty0
  \ifdim\onepageheight<\textheight
    \ifdim\onepageheight>\dimexpr\pagegoal-\pagetotal\relax\newpage\fi
  \fi
  \ifdim\prevdepth>-1000pt
    \vskip\dimexpr\baselineskip-\prevdepth-\ht\strutbox+\parskip\relax
  \fi
  \unvbox\onepagebox
  \prevdepth=\onepagedepth}
";

/// The paragraphs in `el`, or all of it where it has none.
fn lines_of(el: &HtmlElement) -> Vec<&HtmlElement> {
    let mut out: Vec<_> = el
        .children
        .iter()
        .filter_map(|c| match c {
            HtmlNode::Element(e) if is_block(e) => Some(lines_of(e)),
            _ => None,
        })
        .flatten()
        .collect();
    if out.is_empty() {
        out.push(el);
    }
    out
}

/// How a column of a table stands.
fn standing(side: Option<&str>) -> &'static str {
    match side {
        Some("right") => ">{\\raggedleft\\arraybackslash}",
        Some("center") => ">{\\centering\\arraybackslash}",
        _ => "",
    }
}

/// Text with LaTeX's special characters made ordinary.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let greek = |c: Option<char>| c.is_some_and(|c| ('\u{370}'..'\u{400}').contains(&c));
    let mut last = None;
    let mut left = text.chars().peekable();
    while let Some(c) = left.next() {
        // A letter for an amount, and not one of a word in Greek.
        let alone = !greek(last) && !greek(left.peek().copied());
        last = Some(c);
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
            // Hyphens and spaces that few fonts have.
            '\u{ad}' => out.push_str("\\-"),
            '\u{2010}' => out.push('-'),
            '\u{2011}' => out.push_str("\\mbox{-}"),
            '\u{2012}' => out.push('\u{2013}'),
            '\u{2015}' => out.push('\u{2014}'),
            '\u{2002}' => out.push_str("\\enspace{}"),
            '\u{2003}' => out.push_str("\\quad{}"),
            '\u{2006}' | '\u{2009}' | '\u{200a}' | '\u{202f}' => out.push_str("\\,"),
            '\u{200b}' => out.push_str("\\hspace{0pt}"),
            '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' => {}
            '\u{2212}' => out.push_str("\\textminus{}"),
            'μ' if alone => out.push_str("\\textmu{}"),
            'Ω' if alone => out.push_str("\\textohm{}"),
            '′' => out.push_str("\\ensuremath{'}"),
            '☐' => out.push_str(BOX),
            '☑' => {
                // The box alone would not start a paragraph.
                let _ = write!(out, "\\mbox{{\\rlap{{$\\checkmark$}}{BOX}}}");
            }
            '☒' => out.push_str("$\\boxtimes$"),
            // Asks for a sign that is no emoji.
            '\u{fe0e}' => {}
            '″' => out.push_str("\\ensuremath{''}"),
            '₀'..='₉' => {
                let digit = c as u32 - '₀' as u32;
                let _ = write!(out, "\\textsubscript{{{digit}}}");
            }
            '⁰' | '⁴'..='⁹' => {
                let digit = c as u32 - '⁰' as u32;
                let _ = write!(out, "\\textsuperscript{{{digit}}}");
            }
            c if in_every_font(c) || greek(Some(c)) && !alone => out.push(c),
            c => match latex_maths::sign(c) {
                Some(name) => {
                    let _ = write!(out, "\\ensuremath{{\\{name}}}");
                }
                None => out.push(c),
            },
        }
    }
    out
}

/// Whether pdfLaTeX has a letter for `c`: those of European languages in Latin
/// script, and the usual marks.
fn in_every_font(c: char) -> bool {
    c < '\u{180}' || "ȘșȚț–—‘’‚“”„…•†‡‰‹›€™".contains(c)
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

/// Whether the first of the words in `el` has a space before it.
fn starts_with_space(el: &HtmlElement) -> bool {
    let mut inside = el
        .children
        .iter()
        .filter(|c| !matches!(c, HtmlNode::Tag(_)));
    match inside.next() {
        Some(HtmlNode::Text(text, _)) => text.starts_with(char::is_whitespace),
        Some(HtmlNode::Element(el)) => starts_with_space(el),
        _ => false,
    }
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
pub(crate) fn label(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '.' | '_'))
        .collect()
}

impl<'a> Writer<'a> {
    /// Turns the pages from here on, if they do not lie this way already.
    fn lie(&mut self, side: bool) {
        if std::mem::replace(&mut self.sideways[0], side) == side {
            return;
        }
        self.paragraph_break();
        self.out.push_str(match side {
            true => "\\begin{landscape}",
            false => "\\end{landscape}",
        });
        self.paragraph_break();
    }

    /// Goes on to the next page, or to one on a side.
    fn clear_page(&mut self, next: NextPage) {
        self.paragraph_break();
        let here = self.out.trim_end();
        if !here.is_empty() && !here.ends_with("\\clearpage") {
            self.out.push_str("\\clearpage\n");
        }
        let side = match next {
            NextPage::Any => return,
            NextPage::Odd => ODD_PAGE,
            NextPage::Even => EVEN_PAGE,
        };
        self.out.push_str(side);
    }

    /// Has the pages count from the start again.
    fn count_from(&mut self, count: &Count) {
        let look = count.look.as_deref().and_then(latex_edges::signs);
        if let Some(look) = look {
            self.figures[0] = look;
            if !count.within {
                self.figures[1] = look;
            }
            // Which has them start at 1.
            let _ = writeln!(self.out, "\\pagenumbering{{{look}}}");
        }
        if look.is_none() || count.from != 1 {
            let _ = writeln!(self.out, "\\setcounter{{page}}{{{}}}", count.from);
        }
        self.out.push('\n');
    }

    /// Whether there are words before this.
    fn started(&self) -> bool {
        !self.out.trim().is_empty()
    }

    fn paragraph_break(&mut self) {
        if self.in_cell {
            // Table cells are paragraph boxes, where \par is allowed anywhere.
            // It does nothing at the start of one.
            let before = self.out.trim_end();
            let starts = [" &", "\\\\", "\\hline", "{"];
            let first = self.out.len() == self.cell_starts;
            if !first
                && !self.out.ends_with("\\par ")
                && !starts.iter().any(|s| before.ends_with(s))
            {
                self.out.push_str("\\par ");
            }
            return;
        }
        let trimmed = self.out.trim_end_matches([' ', '\n']).len();
        self.out.truncate(trimmed);
        if starts_item(&self.out) {
            // The first paragraph of a list's item.
            self.out.push(' ');
        } else if self.out.ends_with("\\centering") {
            self.out.push('\n');
        } else if !self.out.is_empty() {
            self.out.push_str("\n\n");
        }
    }

    /// What `write` writes, on its own.
    fn apart(&mut self, write: impl FnOnce(&mut Self)) -> String {
        let out = std::mem::take(&mut self.out);
        write(self);
        std::mem::replace(&mut self.out, out)
    }

    /// The words of a heading or a caption as a list of them has them:
    /// without footnotes, and without the first `letters`, its number.
    fn short(&mut self, el: &HtmlElement, letters: usize) -> String {
        let outside = std::mem::replace(&mut self.in_contents, true);
        self.swallow = letters;
        let words = self.apart(|w| w.line(el));
        self.swallow = 0;
        self.in_contents = outside;
        words.trim().to_owned()
    }

    fn heading(&mut self, el: &HtmlElement, level: usize) {
        self.paragraph_break();
        // All of them have it before them, by what is said at the top.
        let own = self.out.trim_end_matches('\n').len() + 1;
        if level == 1
            && self.edges.preamble.contains(turns::RIGHT_HAND)
            && self.out.get(..own).is_some_and(|o| o.ends_with(ODD_PAGE))
        {
            self.out.truncate(own - ODD_PAGE.len());
            self.out.push('\n');
        }
        let command = HEADINGS[level - 1];
        let id = attr(el, "id");
        let counted = self.counts.numbers.heading(el);
        if let Some((way, _)) = counted {
            let turn = self.counts.turn_to(way);
            self.out.push_str(&turn);
        }
        let letters = counted.map_or(0, |(_, letters)| letters);
        let listed = self.counts.is_listed(id);
        // LaTeX would give it a number, or a line in the contents.
        let bare = counted.is_none()
            && (self.counts.numbers.ways() > 0 || self.counts.has_contents() && !listed);
        let short = self.short(el, letters);
        let start = self.out.len();
        let _ = write!(self.out, "\\{command}");
        if bare {
            self.out.push('*');
        } else if words_of(el) != text_of(el) {
            let _ = write!(self.out, "[{{{short}}}]");
        }
        self.out.push('{');
        self.in_heading = true;
        self.swallow = letters;
        self.line(el);
        self.swallow = 0;
        self.in_heading = false;
        self.out.push('}');
        if let Some(label) = id.and_then(|id| self.counts.label(id)) {
            let _ = write!(self.out, "\\label{{{label}}}");
        }
        self.out.push_str(&std::mem::take(&mut self.for_index));
        self.land(self.floating, "\n");
        if bare && listed {
            let _ = write!(
                self.out,
                "\n\\addcontentsline{{toc}}{{{command}}}{{{short}}}"
            );
        }
        self.heading = Some((start, self.out.len(), short, id.map(str::to_owned)));
        self.out.push_str("\n\n");
    }

    /// Writes what a template has before the writing where LaTeX has a place
    /// for it. Says whether it has.
    fn front(&mut self, el: &HtmlElement, slot: &str) -> bool {
        let heading = docx_contents::level(el).is_some();
        match slot {
            "subtitle" | "author" | "authors" | "byline" | "date" if !heading => {
                if self.title.is_none() || self.started() && !self.titled {
                    return false;
                }
                for line in lines_of(el) {
                    let out = std::mem::take(&mut self.out);
                    // A footnote on a name is LaTeX's thanks, as in a title.
                    let before = std::mem::replace(&mut self.in_title, true);
                    self.line(line);
                    self.in_title = before;
                    let words = std::mem::replace(&mut self.out, out);
                    let words = closed(words.trim());
                    if words.is_empty() {
                        continue;
                    }
                    match slot {
                        "subtitle" => {
                            if let Some(title) = &mut self.title {
                                let _ = write!(title, " \\\\ \\large {words}");
                            }
                        }
                        "date" => self.date = words,
                        _ => self.authors.push(words),
                    }
                }
                true
            }
            "abstract" => {
                // The first heading in it is its name.
                let name = heading && !self.in_abstract;
                if name {
                    let name = self.short(el, 0);
                    if name != "Abstract" || !self.english {
                        let _ = writeln!(self.out, "\\renewcommand{{\\abstractname}}{{{name}}}");
                    }
                }
                if !self.in_abstract {
                    self.paragraph_break();
                    self.out.push_str("\\begin{abstract}\n");
                    self.in_abstract = true;
                }
                if !name {
                    let start = self.out.len();
                    self.named(el);
                    if self.out[..start].ends_with("{abstract}\n") {
                        let words = self.out.split_off(start);
                        self.out.push_str(words.trim_start());
                    }
                }
                if front::is_last(el) {
                    let end = self.out.trim_end().len();
                    self.out.truncate(end);
                    self.out.push_str("\n\\end{abstract}\n\n");
                    self.in_abstract = false;
                }
                true
            }
            _ => false,
        }
    }

    /// A list of contents, figures or tables that LaTeX makes.
    fn made_list(&mut self, el: &HtmlElement, list: List) {
        self.paragraph_break();
        let title = el.children.iter().find_map(|c| match c {
            HtmlNode::Element(e) if docx_contents::level(e).is_some() => Some(e),
            _ => None,
        });
        let title = title.map(|e| self.short(e, 0));
        let (command, name, own, file) = match &list {
            List::Contents => {
                let own = ("tableofcontents", "contentsname", "Contents", "toc");
                (own.0.into(), own.1.into(), own.2, own.3.into())
            }
            List::Of(float) => {
                let (own, file) = match float.as_str() {
                    "table" => ("List of Tables", "lot".into()),
                    "figure" => ("List of Figures", "lof".into()),
                    float => ("", format!("lo{float}")),
                };
                (
                    format!("listof{float}s"),
                    format!("list{float}name"),
                    own,
                    file,
                )
            }
        };
        if let Some(depth) = self.counts.depth.filter(|_| list == List::Contents) {
            let _ = writeln!(self.out, "\\setcounter{{tocdepth}}{{{depth}}}");
        }
        match title {
            Some(title) => {
                if title != own || !self.english {
                    let _ = writeln!(self.out, "\\renewcommand{{\\{name}}}{{{title}}}");
                }
                let _ = write!(self.out, "\\{command}");
            }
            // The list alone, with no heading over it.
            None => {
                let _ = write!(self.out, "\\makeatletter\\@starttoc{{{file}}}\\makeatother");
            }
        }
        self.paragraph_break();
    }

    fn figure(&mut self, el: &HtmlElement) {
        self.paragraph_break();
        let id = attr(el, "id");
        let caption = el.children.iter().find_map(|c| match c {
            HtmlNode::Element(e) if tag(e) == "figcaption" => self.counts.numbers.caption(e),
            _ => None,
        });
        let counted = caption
            .as_ref()
            .and_then(|(name, ..)| self.counts.float(name));
        let counted = counted.map(str::to_owned);
        let float = counted.as_deref().unwrap_or(match contains(el, "table") {
            true => "table",
            false => "figure",
        });
        let across = if across::is(el) { "*" } else { "" };
        // LaTeX puts none inside another, or in a table.
        // One with no caption is not looked for by its number, so it stays
        // where it is (issue #514).
        let stays = across.is_empty() && !contains(el, "figcaption");
        let inside = self.in_figure || self.in_cell || self.in_own_box || self.kept || stays;
        let middle = inside && !(self.in_figure || self.in_cell);
        let floating = std::mem::replace(&mut self.floating, true);
        let outside = std::mem::replace(&mut self.in_figure, true);
        if middle {
            self.out.push_str("\\begin{center}\n");
        } else if !inside {
            // One across both columns goes at the top or on a page of its own.
            let places = if across.is_empty() { "htbp" } else { "tbp" };
            let _ = writeln!(
                self.out,
                "\\begin{{{float}{across}}}[{places}]\n\\centering"
            );
        }
        if counted.is_none() {
            self.anchor(id);
        }
        // Figures with no caption count in Typst, and not in LaTeX.
        if let Some((.., passed @ 1..)) = caption.as_ref().filter(|_| counted.is_some()) {
            let _ = writeln!(self.out, "\\addtocounter{{{float}}}{{{passed}}}");
        }
        for child in &el.children {
            match child {
                HtmlNode::Element(c) if tag(c) == "figcaption" => {
                    let trimmed = self.out.trim_end().len();
                    self.out.truncate(trimmed);
                    let letters = caption
                        .as_ref()
                        .filter(|_| counted.is_some())
                        .map_or(0, |(name, number, _)| {
                            (name.to_owned() + number).chars().count()
                        });
                    let _ = write!(
                        self.out,
                        "\n\\caption{}{}",
                        if inside { "of" } else { "" },
                        if counted.is_none() { "*" } else { "" }
                    );
                    if inside {
                        let _ = write!(self.out, "{{{float}}}");
                    }
                    if counted.is_some() && words_of(c) != text_of(c) {
                        let short = self.short(c, letters);
                        let short = self.without_mark(&short);
                        let _ = write!(self.out, "[{{{short}}}]");
                    }
                    self.swallow = letters;
                    let mut words = self.apart(|w| w.inlines(c));
                    self.swallow = 0;
                    if counted.is_some() {
                        words = self.without_mark(&words);
                    }
                    let _ = write!(self.out, "{{{words}}}");
                    if counted.is_some()
                        && let Some(label) = id.and_then(|id| self.counts.label(id))
                    {
                        let _ = write!(self.out, "\\label{{{label}}}");
                    }
                    self.out.push('\n');
                }
                HtmlNode::Element(c) if is_block(c) => self.block(c),
                other => self.inline(other),
            }
        }
        let trimmed = self.out.trim_end().len();
        self.out.truncate(trimmed);
        if middle {
            self.out.push_str("\n\\end{center}");
        } else if !inside {
            let _ = write!(self.out, "\n\\end{{{float}{across}}}");
        }
        self.in_figure = outside;
        self.land(floating, "\n");
        self.paragraph_break();
        self.figure_alt = None;
    }

    /// What a style of the document's own puts a colour behind, or a line
    /// down the side of.
    fn own_box(&mut self, el: &HtmlElement, name: &str, look: &StyleLook) {
        // `boxed` alone is the maths command.
        let env = match name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            true => format!("{name}-box"),
            false => {
                let known = self.own_boxes.iter().position(|(n, _)| n == name);
                format!("own-box-{}", known.unwrap_or(self.own_boxes.len()) + 1)
            }
        };
        if !self.own_boxes.iter().any(|(n, _)| n == name) {
            let hex = |c: &str| c.trim_start_matches('#').to_uppercase();
            let mut drawn = String::new();
            let mut say = String::from(
                "enhanced, breakable, frame hidden, sharp corners, boxrule=0pt, boxsep=0pt, left=8pt, right=8pt, top=8pt, bottom=8pt, before skip=0.8\\baselineskip, after skip=0.8\\baselineskip, parbox=false",
            );
            match &look.fill {
                Some(fill) => {
                    let _ = writeln!(drawn, "\\definecolor{{{env}}}{{HTML}}{{{}}}", hex(fill));
                    let _ = write!(say, ", colback={env}");
                }
                None => say.push_str(", opacityback=0"),
            }
            if let Some(bar) = &look.bar {
                let _ = writeln!(drawn, "\\definecolor{{{env}-line}}{{HTML}}{{{}}}", hex(bar));
                let _ = write!(say, ", borderline west={{2pt}}{{0pt}}{{{env}-line}}");
            }
            if let Some(cm) = look.indent {
                let _ = write!(say, ", left skip={cm}cm");
            }
            let _ = writeln!(drawn, "\\newtcolorbox{{{env}}}{{{say}}}");
            self.own_boxes.push((name.to_owned(), drawn));
        }
        self.paragraph_break();
        self.anchor(attr(el, "id"));
        let _ = writeln!(self.out, "\\begin{{{env}}}");
        if let Some(light) = look.on_dark().filter(|_| has_heading(el)) {
            let light = light.trim_start_matches('#').to_uppercase();
            let _ = writeln!(self.out, "\\definecolor{{headings}}{{HTML}}{{{light}}}");
        }
        // A box starts afresh inside.
        self.out.push_str(match self.to_a_side {
            Some("center") => "\\centering\n",
            Some("flushright") => "\\raggedleft\n",
            _ => "",
        });
        let floating = std::mem::replace(&mut self.floating, true);
        self.in_own_box = true;
        let hang = std::mem::replace(&mut self.hang, own_styles::hang(el));
        if self.hang.is_some() && !contains(el, "p") {
            self.start_hanging();
        }
        self.children(el);
        self.hang = hang;
        self.in_own_box = false;
        let trimmed = self.out.trim_end().len();
        self.out.truncate(trimmed);
        let _ = write!(self.out, "\n\\end{{{env}}}");
        self.land(floating, "\n");
        self.paragraph_break();
    }

    /// Pictures next to each other, `columns` in a row, all in one float:
    /// LaTeX would let two of them go to different pages.
    fn beside(&mut self, el: &HtmlElement, columns: usize) {
        let mut inside = self.in_figure || self.in_cell || self.in_own_box || self.kept;
        self.paragraph_break();
        let floating = std::mem::replace(&mut self.floating, true);
        let outside = std::mem::replace(&mut self.in_figure, true);
        // They stay where they are when none has a caption, as one does.
        let stays = !inside && !contains(el, "figcaption");
        inside |= stays;
        if stays {
            self.out.push_str("\\begin{center}\n");
        } else if !inside {
            self.out.push_str("\\begin{figure}[htbp]\n\\centering\n");
        }
        let outer_room = self.sure_room;
        // With about the gaps they have on Quoin's pages.
        let shares = crate::laid_out::shares(el, columns);
        let all = 1.0 - 0.02 * (columns - 1) as f64;
        let pictures: Vec<_> = crate::laid_out::pictures(el).collect();
        // Those of a last row that is not full start at its start.
        let full = pictures.len() - pictures.len() % columns;
        for (n, picture) in pictures.iter().enumerate() {
            if n > 0 {
                let gap = match n % columns {
                    0 => "\n\n\\medskip\n",
                    _ if n > full => "\\hspace{0.02\\linewidth}\n",
                    _ => "\\hfill\n",
                };
                self.out.push_str(gap);
            }
            let share = shares[n % columns];
            self.sure_room = SURE_ROOM * share;
            let width = all * share;
            let _ = writeln!(
                self.out,
                "\\begin{{minipage}}[t]{{{width:.3}\\linewidth}}\n\\vspace{{0pt}}\\centering"
            );
            self.children(picture);
            let trimmed = self.out.trim_end().len();
            self.out.truncate(trimmed);
            self.out.push_str("\n\\end{minipage}");
        }
        if full < pictures.len() {
            self.out.push_str("\\hspace*{\\fill}");
        }
        if stays {
            self.out.push_str("\n\\end{center}");
        } else if !inside {
            self.out.push_str("\n\\end{figure}");
        }
        self.sure_room = outer_room;
        self.in_figure = outside;
        self.land(floating, "\n");
        self.paragraph_break();
    }

    /// The words of a caption without the mark after its number, which LaTeX
    /// puts there.
    fn without_mark(&mut self, words: &str) -> String {
        let space = [' ', '~', '\n'];
        let words = words.trim_start_matches(space);
        match words.chars().next() {
            Some(mark @ (':' | '.' | '\u{2013}' | '\u{2014}' | '-')) => {
                self.after_number.get_or_insert(mark);
                words[mark.len_utf8()..].trim_start_matches(space).into()
            }
            _ => words.into(),
        }
    }

    /// The list of works, under its heading.
    fn works(&mut self, el: &HtmlElement, list: &str) {
        for child in &el.children {
            if let HtmlNode::Element(e) = child
                && docx_contents::level(e).is_some()
            {
                self.block(e);
            }
        }
        self.paragraph_break();
        self.out.push_str(list);
        self.paragraph_break();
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
        if front::slot(el).is_some_and(|slot| self.front(el, slot)) {
            return;
        }
        let list = self.works.as_ref().map(Works::list);
        if let Some(list) = list.filter(|_| latex_cites::is_list(el)) {
            return self.works(el, list);
        }
        if attr(el, "role") == Some("doc-toc") && !self.in_contents {
            if let Some(list) = self.counts.list(el) {
                return self.made_list(el, list);
            }
            self.in_contents = true;
            self.block(el);
            self.in_contents = false;
            return;
        }
        self.named(el);
    }

    fn named(&mut self, el: &HtmlElement) {
        let name = tag(el);
        let id = attr(el, "id");
        match name.as_str() {
            "head" => {}
            "h1" => {
                // Typst writes the document's title as <h1>.
                let out = std::mem::take(&mut self.out);
                self.in_title = true;
                self.line(el);
                self.in_title = false;
                let words = closed(&std::mem::replace(&mut self.out, out));
                self.title = Some(words.clone());
                self.paragraph_break();
                if self.started() {
                    // LaTeX has its title start a page. A letter's subject
                    // is under who it is from and to.
                    let way = match self.title_side {
                        Some("center") => "\\centering ",
                        Some("right") => "\\raggedleft ",
                        _ => "",
                    };
                    let _ = writeln!(self.out, "\\section*{{{way}{words}}}\n");
                    return;
                }
                self.titled = true;
                self.out.push_str("\\maketitle\n");
                // The title has the first page start as the others.
                if let Some(style) = self.edges.first {
                    let _ = writeln!(self.out, "\\thispagestyle{{{style}}}");
                }
                self.out.push('\n');
            }
            "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.heading(el, docx_contents::level(el).unwrap_or(1));
            }
            "p" => {
                self.paragraph_break();
                if self.starts_flush() {
                    self.out.push_str("\\noindent ");
                }
                self.anchor(id);
                self.start_hanging();
                self.inlines(el);
                self.paragraph_break();
                self.flowed = Some(self.out.trim_end().len());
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
                let ends = self.out.trim_end().len();
                let over = self.heading.take().filter(|(_, end, ..)| *end == ends);
                let mut words = String::new();
                if let Some((start, _, title, id)) = over {
                    self.out.truncate(start);
                    self.paragraph_break();
                    let id = id.as_deref();
                    let listed = self.counts.is_listed(id);
                    if listed {
                        // It is for the page that the index starts on.
                        self.out.push_str("\\clearpage\n");
                    }
                    self.anchor(id);
                    if listed {
                        let _ = writeln!(
                            self.out,
                            "\\phantomsection\\addcontentsline{{toc}}{{section}}{{{title}}}"
                        );
                    }
                    words = title;
                } else {
                    self.paragraph_break();
                }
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
                // The heading's number goes before that of a clause as LaTeX
                // counts it, where it does.
                let counts = !self.counts.numbers.patterns().is_empty();
                let over = form.over.filter(|_| counts).map(|n| HEADINGS[n - 1]);
                let before = match over {
                    Some(heading) => format!("\\the{heading}."),
                    None => escape(&form.before),
                };
                // What points to an item says its number without a full stop,
                // and LaTeX's own "(a)" has its brackets in the list alone.
                let level = match level {
                    None if self.counts.items && env == "enumerate" && self.numbered == 2 => {
                        Some(&levels[1])
                    }
                    level => level,
                };
                if let Some((level, ..)) = level {
                    let command = match form.kind {
                        'a' => "alph",
                        'A' => "Alph",
                        'i' => "roman",
                        'I' => "Roman",
                        _ => "arabic",
                    };
                    let number = format!("{before}\\{command}{{enum{level}}}");
                    let after = escape(&form.after);
                    if self.counts.items {
                        let said = after.trim_end_matches('.');
                        let _ = writeln!(
                            self.out,
                            "\\renewcommand{{\\theenum{level}}}{{{number}{said}}}"
                        );
                    }
                    let _ = writeln!(
                        self.out,
                        "\\renewcommand{{\\labelenum{level}}}{{{number}{after}}}"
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
                        if let Some(ticked) = boxes::ticked(li) {
                            let tick = if ticked { "\\rlap{$\\checkmark$}" } else { "" };
                            let _ = write!(self.out, "\\item[{tick}{BOX}] ");
                        } else if plain {
                            self.out.push_str("\\item[] ");
                        } else if letters && counter.last() > 26 {
                            let label = escape(&form.letters(counter.last()));
                            let _ = write!(self.out, "\\item[{{{label}}}] ");
                        } else {
                            self.out.push_str("\\item ");
                        }
                        self.anchor(attr(li, "id"));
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
            "figure" => self.figure(el),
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
            // It would stop LaTeX in a table, and do nothing twice over.
            "div" if let Some(space) = spaces::of(el) => {
                if self.in_cell {
                    // Under the line of the words beside it, as they are at
                    // the top. No words hold a cell open.
                    if space.share.is_none() {
                        let high = space.high;
                        let _ = write!(self.out, "\\rule[-{high:.0}pt]{{0pt}}{{{high:.0}pt}}");
                    }
                } else {
                    let high = match space.share {
                        Some(share) => format!("\\stretch{{{share}}}"),
                        None => format!("{:.0}pt", space.high),
                    };
                    self.paragraph_break();
                    let _ = write!(self.out, "\\vspace*{{{high}}}\n\n");
                }
            }
            "div" if let Some(next) = turns::page_break(el) => {
                self.paragraph_break();
                if !self.in_cell && self.started() {
                    self.clear_page(next);
                    self.out.push('\n');
                }
            }
            // In a class with two columns this goes on to the next of them.
            "div" if turns::is_column_break(el) => {
                self.paragraph_break();
                if self.in_columns {
                    self.out.push_str("\\columnbreak\n");
                } else if !self.in_cell {
                    self.out.push_str("\\newpage\n");
                }
            }
            "div" if turns::turn(el).is_some() => {
                if let Some(turn) = turns::turn(el).filter(|_| !self.in_cell) {
                    let (side, main) = match turn {
                        Turn::To { side, within: true } => (side, self.sideways[1]),
                        Turn::To { side, .. } => (side, side),
                        Turn::Back => (self.sideways[1], self.sideways[1]),
                    };
                    self.sideways[1] = main;
                    self.lie(side);
                    // A chapter's own numbers end with it, and count on.
                    if matches!(turn, Turn::Back) && self.figures[0] != self.figures[1] {
                        self.figures[0] = self.figures[1];
                        self.clear_page(NextPage::Any);
                        let _ = write!(
                            self.out,
                            "\\renewcommand{{\\thepage}}{{\\{}{{page}}}}\n\n",
                            self.figures[0]
                        );
                    }
                }
            }
            "div" if let Some(count) = turns::count(el) => {
                if !self.in_cell {
                    self.clear_page(count.next);
                    self.count_from(&count);
                }
            }
            "div" if let Some(columns) = crate::laid_out::beside(el) => {
                self.beside(el, columns);
            }
            "div" if self.side(el).is_some() => {
                let env = match self.side(el) {
                    Some("center") => "center",
                    Some("left") => "flushleft",
                    _ => "flushright",
                };
                self.paragraph_break();
                let _ = writeln!(self.out, "\\begin{{{env}}}");
                let outside = self.to_a_side.replace(env);
                self.children(el);
                self.to_a_side = outside;
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                let _ = write!(self.out, "\n\\end{{{env}}}");
                // Words in the middle or at a side are a paragraph as well.
                self.flowed = ends_in_words(el).then_some(self.out.len());
                self.paragraph_break();
            }
            "div"
                if let Some((name, look)) = own_styles::drawn(el)
                    && !(self.in_own_box || self.in_cell || self.in_figure) =>
            {
                self.own_box(el, name, &look);
            }
            "div"
                if let Some(columns) = laid_out::columns(el)
                    && !self.all_in_columns
                    && !self.in_columns
                    && !(self.in_own_box || self.in_cell || self.in_figure) =>
            {
                self.paragraph_break();
                self.anchor(id);
                let _ = writeln!(self.out, "\\begin{{multicols}}{{{columns}}}");
                let floating = std::mem::replace(&mut self.floating, true);
                self.in_columns = true;
                let kept = std::mem::replace(&mut self.kept, true);
                self.children(el);
                (self.in_columns, self.kept) = (false, kept);
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                self.out.push_str("\n\\end{multicols}");
                self.land(floating, "\n");
                self.paragraph_break();
            }
            "div"
                if rules::is_kept(el)
                    && !(self.kept || self.in_own_box || self.in_cell || self.in_figure) =>
            {
                self.paragraph_break();
                self.anchor(id);
                self.out.push_str("\\begin{onepage}\n");
                let floating = std::mem::replace(&mut self.floating, true);
                (self.kept, self.keeps) = (true, true);
                self.children(el);
                self.kept = false;
                let trimmed = self.out.trim_end().len();
                self.out.truncate(trimmed);
                self.out.push_str("\n\\end{onepage}");
                self.land(floating, "\n");
                self.paragraph_break();
            }
            "div" if own_styles::hang(el).is_some() || own_styles::left(el).is_some() => {
                self.paragraph_break();
                self.anchor(id);
                let left = own_styles::left(el).filter(|_| !self.in_cell);
                if let Some(cm) = left {
                    let _ = writeln!(self.out, "{{\\leftskip={cm}cm\\relax");
                }
                let hang = own_styles::hang(el).or(self.hang);
                let before = std::mem::replace(&mut self.hang, hang);
                if !contains(el, "p") {
                    self.start_hanging();
                }
                self.children(el);
                self.hang = before;
                self.paragraph_break();
                if left.is_some() {
                    // The paragraph has to end in there.
                    self.out.push('}');
                    self.paragraph_break();
                }
            }
            // What a template sets apart, such as the lines of a title page.
            "div" => {
                self.paragraph_break();
                if self.all_indented && !self.in_cell && ends_in_words(el) && !contains(el, "p") {
                    self.out.push_str("\\noindent ");
                }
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

    /// Writes the space that `el` starts with before its group, which opens
    /// at `start`, as it would be lost in it.
    fn space_before(&mut self, el: &HtmlElement, start: usize) {
        let ends = |c: char| c.is_whitespace() || c == '{';
        let before = &self.out[..start];
        if starts_with_space(el) && !before.is_empty() && !before.ends_with(ends) {
            self.out.insert(start, ' ');
        }
    }

    fn at_line_start(&self) -> bool {
        let line = self.out.rsplit('\n').next().unwrap_or("");
        line.trim().is_empty() || line.trim_end().ends_with("\\par") || starts_item(line)
    }

    /// A target that links in the document can point to.
    fn anchor(&mut self, id: Option<&str>) {
        if let Some(id) = id.and_then(|id| self.counts.label(id)) {
            let _ = write!(self.out, "\\phantomsection\\label{{{id}}}");
        }
    }

    /// Has the paragraph that starts here hang, where its style says so.
    /// Whether LaTeX would have the paragraph that starts here further in, and
    /// the page has not, as none is right before it.
    fn starts_flush(&self) -> bool {
        if !self.indented
            || self.in_cell
            || self.in_note
            || self.to_a_side.is_some()
            || self.hang.is_some()
        {
            return false;
        }
        let before = self.out.trim_end();
        let line = before.rsplit('\n').next().unwrap_or_default();
        // LaTeX sees to the one under a heading, and to the first of a list or
        // a box.
        let known = [
            "\\begin{",
            "\\item",
            "\\section",
            "\\subsection",
            "\\subsubsection",
            "\\chapter",
            "\\paragraph",
        ];
        self.flowed != Some(before.len()) && !known.iter().any(|k| line.starts_with(k))
    }

    fn start_hanging(&mut self) {
        if let Some(cm) = self.hang {
            let _ = write!(
                self.out,
                "\\hangindent={cm}cm\\relax\\hangafter=1\\relax\\noindent "
            );
            self.hung_from = self.out.len();
        }
    }

    /// A tab in a paragraph that hangs, where `tabto` loses count. The first
    /// one gets to where the other lines start.
    fn tab_in_hanging(&mut self, cm: f64) {
        let words = self.out.get(self.hung_from..).unwrap_or_default();
        let count = |of: char| words.matches(of).count();
        let whole = count('{') == count('}') && count('$') % 2 == 0;
        let simple = !words.contains("\n") && !words.contains("\\quad{}");
        if whole && simple && !words.trim().is_empty() && words.len() as f64 * 0.2 < cm {
            let boxed = format!("\\makebox[{cm}cm][l]{{{}}}", words.trim_end());
            self.out.truncate(self.hung_from);
            self.out.push_str(&boxed);
        } else {
            self.out.push_str("\\quad{}");
        }
    }

    fn inlines(&mut self, el: &HtmlElement) {
        for (n, child) in el.children.iter().enumerate() {
            let gap =
                matches!(child, HtmlNode::Element(e) if rules::is_gap(e) && !rules::is_dots(e));
            if gap && rules::is_empty(&el.children[n + 1..]) {
                // LaTeX drops one that a line ends with.
                self.out.push_str("\\hspace*{\\fill}");
                return;
            }
            self.inline(child);
        }
    }

    fn wrap(&mut self, command: &str, el: &HtmlElement) {
        self.space_before(el, self.out.len());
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
                let end = text.char_indices().nth(self.swallow);
                let (number, text) = text.split_at(end.map_or(text.len(), |(at, _)| at));
                self.swallow -= number.chars().count();
                let at_start =
                    self.out.is_empty() || self.out.ends_with('\n') || self.out.ends_with('{');
                let text = escape(&collapse(text, at_start));
                // After these, LaTeX reads a bracket or a star as its own.
                let first = text.chars().next().filter(|c| matches!(c, '[' | '*'));
                let before = self.out.trim_end();
                match first.filter(|_| before.ends_with("\\\\") || before.ends_with("\\item")) {
                    Some(first) => {
                        let _ = write!(self.out, "{{{first}}}{}", &text[1..]);
                    }
                    None => self.out.push_str(&text),
                }
            }
            HtmlNode::Frame(frame) => {
                if let Some(picture) = drawn::drawing(&frame.inner) {
                    let alt = self.figure_alt.clone().unwrap_or_default();
                    self.put_picture(
                        picture.ext,
                        picture.bytes,
                        Wide::Points(picture.width),
                        &alt,
                        true,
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
                if let Some(works) = &self.works
                    && let Some(cite) = works.cite(el)
                {
                    self.out.push_str(&cite);
                    return;
                }
                let number = (name == "math").then(|| equation_numbers::of(el));
                let number = number.flatten();
                let counted = number.is_some() && self.counts.equations;
                if !counted {
                    self.anchor(attr(el, "id"));
                }
                match name.as_str() {
                    // Bold in bold is no bolder.
                    "strong" | "b" if self.bold => self.inlines(el),
                    "strong" | "b" => {
                        self.bold = true;
                        self.wrap("textbf", el);
                        self.bold = false;
                    }
                    "em" | "i" => self.wrap("emph", el),
                    "code" | "kbd" | "samp" => self.wrap("texttt", el),
                    "sup" => self.wrap("textsuperscript", el),
                    "sub" => self.wrap("textsubscript", el),
                    "s" | "del" => self.line_through("sout", el),
                    "u" | "ins" => self.line_through("uline", el),
                    "mark" => self.line_through("hl", el),
                    // A line break only means something in the middle of a line.
                    // `\newline` fills the line with room of its own, so that
                    // one in the middle would not be (issue #480).
                    "br" if !self.at_line_start() => {
                        let sides = match self.in_cell {
                            true => self.cell_to_a_side,
                            false => self.to_a_side.is_some() || self.in_title,
                        };
                        self.out.push_str(match sides {
                            true => "\\linebreak ",
                            false => "\\newline ",
                        });
                    }
                    "br" => {}
                    "img" => self.picture(el),
                    "math" => {
                        let tex = math(el);
                        let start = if self.out.ends_with('\n') { "" } else { "\n" };
                        if counted {
                            let id = attr(el, "id").and_then(|id| self.counts.label(id));
                            let label = id.map(|id| format!("\\label{{{id}}}"));
                            let _ = write!(
                                self.out,
                                "{start}\\begin{{equation}}{}\n{tex}\n\\end{{equation}}\n",
                                label.unwrap_or_default()
                            );
                        } else if attr(el, "display") == Some("block") {
                            // Its own number, as text that names it says.
                            let tag = number
                                .map(|n| format!(" \\tag*{{{}}}", escape(n)))
                                .unwrap_or_default();
                            let _ = writeln!(self.out, "{start}\\[ {tex}{tag} \\]");
                        } else {
                            let _ = write!(self.out, "${tex}$");
                        }
                    }
                    "a" => {
                        let href = attr(el, "href").unwrap_or("");
                        let only_words =
                            (el.children.iter()).all(|c| !matches!(c, HtmlNode::Element(_)));
                        if let Some(target) = href.strip_prefix('#')
                            && let Some((before, _)) = page_refs::halves(el)
                        {
                            let name = self.counts.name(target);
                            let _ = write!(self.out, "{}\\pageref{{{name}}}", escape(&before));
                        } else if let Some(target) = href.strip_prefix('#')
                            && only_words
                            && !self.in_contents
                            && let Some(words) = self.counts.reference(target, &text_of(el))
                        {
                            self.out.push_str(&words);
                        } else if let Some(target) = href.strip_prefix('#') {
                            let _ = write!(self.out, "\\hyperref[{}]{{", self.counts.name(target));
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
                    "span" if rules::is_dots(el) => {
                        // LaTeX drops one that a line starts with.
                        self.out.push_str(match self.at_line_start() {
                            true => "\\mbox{}\\dotfill{}",
                            false => "\\dotfill{}",
                        });
                    }
                    "span" if rules::is_gap(el) => {
                        let at_start = self.at_line_start();
                        // LaTeX drops one that a line starts with.
                        self.out.push_str(match at_start {
                            true => "\\hspace*{\\fill}",
                            false => "\\hfill{}",
                        });
                    }
                    "span" if rules::is_tab(el) => {
                        let apart = self.in_heading
                            || self.in_contents
                            || self.in_title
                            || self.to_a_side.is_some();
                        if let Some(cm) = self.hang.filter(|_| !apart && !self.in_cell) {
                            self.tab_in_hanging(cm);
                            return;
                        }
                        let stops = !(apart || self.in_cell || self.in_figure || self.floating);
                        self.out.push_str(match stops {
                            true => TO_STOP,
                            false => "\\quad{}",
                        });
                    }
                    // A line up to the side of the text. The rule with no
                    // width makes room above it to write in.
                    "span" if let Some(high) = rules::fills(el) => {
                        let _ = write!(
                            self.out,
                            "\\rule{{0pt}}{{{:.1}pt}}\\hrulefill{{}}",
                            high + 6.0
                        );
                    }
                    "span" if let Some(high) = rules::to_draw_in(el) => {
                        // The frame has 3.4 points inside its line all round.
                        let _ = write!(
                            self.out,
                            "\\framebox[\\linewidth]{{\\rule{{0pt}}{{{:.1}bp}}}}",
                            (high - 6.8).max(0.0)
                        );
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
                        let start = self.out.len();
                        let mut close = 0;
                        let outer = self.floating;
                        if let Some(colour) = colours::of(el) {
                            let colour = colours::digits(colour);
                            let _ = write!(self.out, "\\textcolor[HTML]{{{colour}}}{{");
                            close += 1;
                        }
                        if let Some(name) =
                            colours::language_of(el).and_then(|l| self.speak(l.code()))
                        {
                            let _ = write!(self.out, "\\foreignlanguage{{{name}}}{{");
                            close += 1;
                        }
                        match colours::size_of(el) {
                            Some(Size::Share(share)) => {
                                let share = f64::from(share) / 100.0;
                                let _ = write!(self.out, "\\sized{{{share}}}{{");
                                close += 1;
                            }
                            Some(size) => {
                                let points = size.among(1.0);
                                let line = points * 1.2;
                                let _ = write!(
                                    self.out,
                                    "{{\\fontsize{{{points}}}{{{line:.1}}}\\selectfont "
                                );
                                close += 1;
                            }
                            None => {}
                        }
                        for (needle, command) in [
                            ("underline", "\\uline{"),
                            ("line-through", "\\sout{"),
                            ("font-weight: bold", "\\textbf{"),
                            ("font-weight: 700", "\\textbf{"),
                            ("font-style: italic", "\\textit{"),
                            ("small-caps", "\\textsc{"),
                        ] {
                            if css.contains(needle) {
                                self.out.push_str(command);
                                close += 1;
                                self.floating |= !command.starts_with("\\text");
                            }
                        }
                        if close > 0 {
                            self.space_before(el, start);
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

    /// Babel's name for the language `code`, which it is then told of.
    fn speak(&mut self, code: &str) -> Option<&'static str> {
        let name = latex_scripts::named(code)?;
        if !self.spoken.contains(&name) {
            self.spoken.push(name);
        }
        Some(name)
    }

    fn picture(&mut self, el: &HtmlElement) {
        let alt = attr(el, "alt").unwrap_or("");
        match attr(el, "src").and_then(data_uri) {
            // LaTeX takes PNG and JPEG as they are.
            Some((ext @ ("png" | "jpeg"), bytes)) => {
                // 96 pixels to the inch is 0.75 pt a pixel.
                let own = || pixel_size(ext, &bytes).map_or(f64::MAX, |(w, _)| f64::from(w) * 0.75);
                let wide = sizes::wide(el).unwrap_or_else(|| Wide::Points(own()));
                self.put_picture(ext, bytes, wide, alt, is_on_its_own(el));
            }
            // Other kinds, such as SVG, are drawn as PNG first.
            _ => match self.world.and_then(|world| drawn::shown(el, world)) {
                Some(picture) if picture.ext == "png" => {
                    let wide = sizes::wide(el).unwrap_or(Wide::Points(picture.width));
                    self.put_picture(picture.ext, picture.bytes, wide, alt, is_on_its_own(el));
                }
                // A GIF still needs converting; say so where the picture goes.
                _ => {
                    let _ = write!(self.out, "\\fbox{{\\emph{{Picture: {}}}}}", escape(alt));
                }
            },
        }
    }

    /// Puts a picture in the line, never wider than the text. `alone` is
    /// whether it has a line of its own.
    fn put_picture(&mut self, ext: &str, bytes: Vec<u8>, wide: Wide, alt: &str, alone: bool) {
        let n = self.pictures.len() + 1;
        let file = format!("picture{n}.{}", if ext == "jpeg" { "jpg" } else { ext });
        let width = match wide {
            Wide::Share(share) if share < 1.0 => format!("{share:.2}\\linewidth"),
            Wide::Points(points) if points < self.sure_room => format!("{points:.1}pt"),
            // The class or a line's place decides how much room there is.
            Wide::Points(points) if points < 400.0 => {
                format!("\\ifdim{points:.1}pt<\\linewidth {points:.1}pt\\else\\linewidth\\fi")
            }
            _ => "\\linewidth".to_owned(),
        };
        // One under another is a paragraph of its own, or it goes beside it.
        let above = self
            .out
            .strip_suffix("}%\n")
            .and_then(|out| out.lines().last());
        if alone && !self.in_cell && above.is_some_and(|l| l.starts_with("\\includegraphics")) {
            self.out.push('\n');
        }
        let starts = (self.out.get(self.cell_starts..)).is_some_and(|out| out.trim().is_empty());
        // LaTeX stands the words beside it in the row at its foot.
        let [up, end] = match self.in_cell && alone && starts {
            true => ["\\raisebox{\\dimexpr\\ht\\strutbox-\\height\\relax}{", "}"],
            false => [""; 2],
        };
        let alt = match alt.split_whitespace().collect::<Vec<_>>().join(" ") {
            alt if alt.is_empty() => alt,
            alt => format!(",alt={{{}}}", escape(&alt)),
        };
        let _ = writeln!(
            self.out,
            "{up}\\includegraphics[width={width}{alt}]{{pictures/{file}}}{end}%"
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
        // A column stands where most of its cells do, its heading aside.
        let look = latex_tables::Table::of(el, &rows, columns);
        let sides: Vec<Option<&str>> = (0..columns)
            .map(|at| {
                let body = rows.iter().filter(|r| !r.iter().all(|c| c.head));
                let cells = body.flat_map(|r| r.iter().filter(|c| c.at == at && c.across == 1));
                let mut each = [(None, 0), (Some("right"), 0), (Some("center"), 0)];
                for cell in cells {
                    let side = self.side(cell.cell).filter(|s| *s != "left");
                    if let Some((_, count)) = each.iter_mut().find(|(s, _)| *s == side) {
                        *count += 1;
                    }
                }
                // Of two that have as many, the first.
                each.iter().rev().max_by_key(|(_, count)| *count)?.0
            })
            .collect();
        let columns_stand: Vec<&str> = sides.iter().map(|s| standing(*s)).collect();
        let wide = match look.taken {
            all if all > 0.99 => String::new(),
            some => format!("{some:.3}"),
        };
        let (name, wide) = match look.is_narrow() {
            true => ("tabular", String::new()),
            false => ("tabularx", format!("{{{wide}\\linewidth}}")),
        };
        let _ = write!(
            self.out,
            "\\noindent\\begin{{{name}}}{wide}{{{}}}\n{}",
            look.columns(&columns_stand),
            look.over(0, true),
        );
        let before = std::mem::replace(&mut self.in_cell, true);
        let outer_room = self.sure_room;
        self.sure_room = outer_room * look.taken / columns as f64;
        for (n, row) in rows.iter().enumerate() {
            let header = row.iter().all(|c| c.head);
            // The column that has been written, from 1.
            let mut done = 0;
            for c in row {
                // Those before it are under a cell from the row above.
                let next = " & ".repeat(c.at.saturating_sub(done.max(1) - 1));
                self.out.push_str(&next);
                if c.across > 1 {
                    // As wide as the columns it takes, so that its words wrap.
                    let over = c.at..(c.at + c.across).min(columns);
                    let [before, after] = look.bars(&over);
                    let _ = write!(
                        self.out,
                        "\\multicolumn{{{}}}{{{before}{}p{{\\dimexpr\\linewidth*{}\\relax}}{after}}}{{",
                        c.across,
                        standing(self.side(c.cell)),
                        look.share(&over),
                    );
                }
                // One that stands apart from its column says so itself.
                let own = self.side(c.cell).filter(|s| *s != "left");
                let apart = c.across == 1 && own != sides[c.at];
                let turned = apart && look.fits(c.at);
                if turned {
                    let [before, after] = look.bars(&(c.at..c.at + 1));
                    let letter = own.map_or("l", |side| &side[..1]);
                    let _ = write!(self.out, "\\multicolumn{{1}}{{{before}{letter}{after}}}{{");
                }
                if done == 0 {
                    self.out.extend(look.height(n));
                }
                if done == 0 {
                    self.out.extend(look.depth(n));
                }
                if let Some(colour) = latex_tables::behind(c) {
                    self.out.push_str(&colour);
                }
                // One that ends below the table has its rows cut short.
                let way = table_look::turned(c.cell);
                let down = c.down.min(rows.len() - n);
                if down > 1 {
                    let wide = if c.across == 1 && look.fits(c.at) {
                        '*'
                    } else {
                        '='
                    };
                    // One on its side goes down from the first of them.
                    let from = if way.is_some() { "[t]" } else { "" };
                    let _ = write!(self.out, "\\multirow{from}{{{down}}}{{{wide}}}{{");
                }
                if apart && !turned {
                    self.out.push_str(match own {
                        Some("right") => "\\raggedleft\\arraybackslash ",
                        Some("center") => "\\centering\\arraybackslash ",
                        _ => "\\raggedright\\arraybackslash ",
                    });
                }
                if let Some(way) = way {
                    let angle = if way == "up" { 90 } else { -90 };
                    let _ = write!(
                        self.out,
                        "\\raisebox{{\\dimexpr\\ht\\strutbox-\\height\\relax}}{{\\rotatebox{{{angle}}}{{\\hspace{{2pt}}"
                    );
                }
                self.cell_starts = self.out.len();
                self.cell_to_a_side = own.is_some();
                let mut held = c.cell.children.iter();
                let bold = held.all(|n| match n {
                    HtmlNode::Element(e) => tag(e) == "strong",
                    n => matches!(n, HtmlNode::Tag(_)),
                });
                if c.head && !bold {
                    self.wrap("textbf", c.cell);
                } else {
                    self.children(c.cell);
                    let end = self.out.trim_end_matches("\\par ").len();
                    self.out.truncate(end);
                    self.space_in_cell();
                }
                // Large letters would be cut by the top edge of the colour.
                if let Some(share) = largest(&self.out[self.cell_starts..])
                    && latex_tables::behind(c).is_some()
                    && way.is_none()
                {
                    let high = format!("\\rule{{0pt}}{{{:.1}em}}", share * 0.8 + 0.2);
                    self.out.insert_str(self.cell_starts, &high);
                }
                if table_look::is_on_dark(c.cell) {
                    // A colour by itself would be a line of its own.
                    let block = self.out[self.cell_starts..].starts_with("\\begin{");
                    let start = if block { "" } else { "\\leavevmode" };
                    let light = format!("{start}\\color[HTML]{{FFFFFF}}");
                    self.out.insert_str(self.cell_starts, &light);
                }
                if way.is_some() {
                    // Several lines need something to end them in.
                    if self.out[self.cell_starts..].contains("\\newline") {
                        let lines = "\\begin{varwidth}{\\textheight}";
                        self.out.insert_str(self.cell_starts, lines);
                        self.out.push_str("\\end{varwidth}");
                    }
                    self.out.push_str("\\hspace{2pt}}}");
                }
                let turned = if turned { 2 } else { 1 };
                for _ in [c.across, down, turned].iter().filter(|n| **n > 1) {
                    self.out.push('}');
                }
                done = c.at + c.across;
            }
            for _ in done.max(1)..columns {
                self.out.push_str(" & ");
            }
            self.out.push_str(" \\\\\n");
            let more = (rows.get(n + 1)).is_some_and(|r| r.iter().all(|c| c.head));
            let last = n + 1 == rows.len();
            self.out
                .push_str(&look.over(n + 1, last || (header && !more)));
        }
        self.in_cell = before;
        self.sure_room = outer_room;
        let _ = write!(self.out, "\\end{{{name}}}");
    }

    /// Puts space between the paragraphs of the cell just written. The first
    /// has none over it, or it would not be level with the next cell's.
    fn space_in_cell(&mut self) {
        let cell = &self.out[self.cell_starts..];
        if self.spaced
            && !cell.contains("\\ttfamily")
            && !cell.contains("\\begin{tabular")
            && let Some(at) = cell.find("\\par ")
        {
            let at = self.cell_starts + at + "\\par".len();
            let space = "\\setlength{\\parskip}{0.5\\baselineskip}";
            self.out.insert_str(at, space);
        }
    }

    /// The side `el` is set to, as LaTeX says it: there, left is the side
    /// that lines start from.
    fn side(&self, el: &HtmlElement) -> Option<&'static str> {
        match crate::laid_out::side(el) {
            Some("left") if self.rtl => Some("right"),
            Some("right") if self.rtl => Some("left"),
            side => side,
        }
    }

    fn package(
        self,
        lang: Option<&str>,
        look: &Look,
        info: &DocumentInfo,
    ) -> Result<Vec<u8>, String> {
        use zip::write::SimpleFileOptions;
        let works = self.works.iter().map(|w| &w.entries);
        let about = info.title.iter().chain(&info.author).chain(&info.keywords);
        let about = about.map(|w| w.as_str());
        let words = self
            .title
            .iter()
            .chain([&self.out, &self.mark, &self.edges.preamble])
            .chain(works);
        let mut words = words.map(String::as_str).chain(about);
        let languages = latex_scripts::languages(lang, &self.spoken, words.clone(), look.font());
        let foreign = words.any(|w| w.chars().any(|c| !in_every_font(c)));
        let mut tex = look.in_latex(PREAMBLE);
        if languages.as_ref().is_some_and(|l| l.lua) {
            tex = tex.replacen(ANY_LATEX, LUA_LATEX, 1);
        } else if foreign {
            tex = tex.replacen(ANY_LATEX, UNICODE_LATEX, 1);
        }
        if let Some(languages) = languages {
            tex.push_str(&languages.preamble);
            if self.works.is_some() {
                // BibLaTeX asks for it with babel.
                tex.push_str("\\usepackage{csquotes}\n");
            }
        }
        if !self.mark.is_empty() {
            tex.push_str("\\usepackage{draftwatermark}\n");
            let _ = writeln!(tex, "\\SetWatermarkText{{{}}}", escape(&self.mark));
            // As they come, five or six letters fill the page.
            let letters = self.mark.chars().count();
            if letters > 6 {
                let _ = writeln!(tex, "\\SetWatermarkScale{{{:.2}}}", 6.0 / letters as f64);
            }
        }
        tex.push_str(&self.edges.preamble);
        if let Some(works) = &self.works {
            tex.push_str(&works.style);
            let _ = writeln!(tex, "\\addbibresource{{{}}}", latex_cites::FILE);
        }
        for (used, package) in [
            ("\\multirow", "multirow"),
            ("\\cellcolor[", "colortbl"),
            ("{varwidth}", "varwidth"),
            ("{landscape}", "pdflscape"),
        ] {
            if self.out.contains(used) {
                let _ = writeln!(tex, "\\usepackage{{{package}}}");
            }
        }
        if self.out.contains("\\begin{multicols}") {
            tex.push_str("\\usepackage{multicol}\n\\setlength{\\columnsep}{2em}\n");
        }
        if self.keeps {
            tex.push_str(ONE_PAGE);
        }
        if !self.own_boxes.is_empty() {
            tex.push_str("\\usepackage[skins,breakable]{tcolorbox}\n");
            for (_, drawn) in &self.own_boxes {
                tex.push_str(drawn);
            }
        }
        if self.out.contains(TO_STOP) {
            let stops: Vec<String> = (1..=12)
                .map(|n| format!("{:.2}cm", f64::from(n) * rules::STOP))
                .collect();
            let _ = writeln!(
                tex,
                "\\usepackage{{tabto}}\n\\TabPositions{{{}}}",
                stops.join(",")
            );
        }
        if self.out.contains(",alt={") {
            tex.push_str(ALT_TEXT);
        }
        if self.counts.items {
            tex.push_str(WHOLE_NUMBERS);
        }
        for (float, name) in self.counts.made() {
            let _ = writeln!(
                tex,
                "\\DeclareCaptionType[fileext=lo{float}]{{{float}}}[{}]",
                escape(name)
            );
        }
        if self.counts.numbers.ways() == 0 {
            tex.push_str(PLAIN_HEADINGS);
        } else if ["\\paragraph{", "\\paragraph["]
            .iter()
            .any(|p| self.out.contains(p))
        {
            tex.push_str("\\setcounter{secnumdepth}{5}\n");
        }
        let between = match self.after_number {
            Some('.') => "period",
            Some('\u{2013}' | '\u{2014}' | '-') if self.english => "endash",
            _ => "",
        };
        if !between.is_empty() {
            let _ = writeln!(tex, "\\captionsetup{{labelsep={between}}}");
        }
        let authors: Vec<String> = info.author.iter().map(|a| escape(a)).collect();
        if let Some(title) = &self.title {
            let named = self.authors.join(" \\and ");
            // A title page that names them would say it twice.
            let start = self.out.split("\\section").next().unwrap_or_default();
            let said = authors.iter().any(|a| start.contains(a.as_str()));
            let authors = match said {
                true => String::new(),
                false if !named.is_empty() => named,
                false => authors.join(" \\and "),
            };
            let _ = writeln!(
                tex,
                "\\title{{{title}}}\n\\author{{{authors}}}\n\\date{{{}}}",
                self.date
            );
        }
        let keywords: Vec<String> = info.keywords.iter().map(|k| escape(k)).collect();
        let about = [
            ("pdftitle", info.title.as_ref().map(|t| escape(t))),
            ("pdfauthor", Some(authors.join(", "))),
            ("pdfkeywords", Some(keywords.join(", "))),
        ];
        for (key, value) in about {
            if let Some(value) = value.filter(|v| !v.is_empty()) {
                let _ = writeln!(tex, "\\hypersetup{{{key}={{{value}}}}}");
            }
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
        if self.out.contains("\\sized{") {
            tex.push_str(SIZED);
        }
        tex.push_str("\n\\begin{document}\n\n");
        for (float, name) in self.counts.names() {
            let _ = writeln!(tex, "\\renewcommand{{\\{float}name}}{{{}}}", escape(name));
        }
        if let Some(style) = self.edges.first.filter(|_| !self.titled) {
            let _ = writeln!(tex, "\\thispagestyle{{{style}}}");
        }
        tex.push_str(own_lines(self.out.trim()).as_ref());
        tex.push_str("\n\n\\end{document}\n");

        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        put("main.tex", tex.as_bytes())?;
        if let Some(works) = &self.works {
            put(latex_cites::FILE, works.entries.as_bytes())?;
        }
        for (name, bytes) in self.pictures.iter().chain(&self.edges.pictures) {
            put(&format!("pictures/{name}"), bytes)?;
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

/// A line that is all of one size with what says so round the rest of it, as
/// a paragraph can end in that but not in bold or a colour.
fn size_outside(line: &str) -> Option<String> {
    let mut rest = line;
    let mut round = 0;
    loop {
        rest = match rest.strip_prefix("\\textcolor[HTML]{") {
            Some(coloured) => coloured.split_once("}{")?.1,
            None => match ["\\textbf{", "\\emph{"].map(|m| rest.strip_prefix(m)) {
                [Some(inside), _] | [_, Some(inside)] => inside,
                _ => break,
            },
        };
        round += 1;
    }
    let before = &line[..line.len() - rest.len()];
    let (size, words) = rest.strip_prefix("\\sized{")?.split_once("}{")?;
    let words = words.strip_suffix(&"}".repeat(round + 1))?;
    // The last sign of the words may be a brace of their own.
    let mut depth = 0;
    let mut escaped = false;
    let inside = words.chars().all(|c| {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        depth >= 0
    });
    let ends = "}".repeat(round);
    (round > 0 && inside && depth == 0 && !escaped)
        .then(|| format!("\\sized{{{size}}}{{{before}{words}{ends}}}"))
}

/// `tex` with each paragraph that is all of one size ended inside of it, as
/// LaTeX has the lines of one as far apart as its end says.
fn own_lines(tex: &str) -> Cow<'_, str> {
    const START: &str = "\n\\sized{";
    if !tex.contains("\\sized{") {
        return Cow::Borrowed(tex);
    }
    let lines = tex.split('\n');
    let lines = lines.map(|l| size_outside(l).map_or(Cow::Borrowed(l), Cow::Owned));
    let tex: &str = &lines.collect::<Vec<_>>().join("\n");
    let mut out = String::with_capacity(tex.len());
    let mut rest = tex;
    while let Some(at) = rest.find(START) {
        let (before, sized) = rest.split_at(at + START.len());
        out.push_str(before);
        let mut depth = 1;
        let mut escaped = false;
        let end = sized.char_indices().find(|(at, c)| {
            match c {
                _ if escaped => {
                    escaped = false;
                    return false;
                }
                '\\' => escaped = true,
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            // What stands between the two groups is not the end.
            depth == 0 && !sized[at + 1..].starts_with('{')
        });
        let Some((end, _)) = end else {
            rest = sized;
            break;
        };
        out.push_str(&sized[..end]);
        rest = &sized[end..];
        let after = &rest[1..];
        if after.is_empty() || after.starts_with("\n\n") || after.starts_with("\n\\end{") {
            out.push_str("\\par");
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Whether there is a heading in `el`.
fn has_heading(el: &HtmlElement) -> bool {
    ["h2", "h3", "h4", "h5", "h6"]
        .iter()
        .any(|h| contains(el, h))
}

/// How narrow the text of a page can be, in points.
const SURE_ROOM: f64 = 330.0;
const ANY_LATEX: &str = "Any LaTeX can build it.";
const LUA_LATEX: &str = "It has letters that need LuaLaTeX (Overleaf: Menu > Compiler > LuaLaTeX).";
const UNICODE_LATEX: &str =
    "It has letters that need LuaLaTeX or XeLaTeX (Overleaf: Menu > Compiler).";

const PREAMBLE: &str = r"% Written by Quoin. Any LaTeX can build it.
\documentclass[11pt]{article}
\usepackage{amsmath}
\usepackage{iftex}
\ifPDFTeX
  \usepackage[T1]{fontenc}
  \usepackage{lmodern}
  \usepackage{amssymb}
\else
  \usepackage{unicode-math}
  \providecommand{\square}{\mdlgwhtsquare}
  \providecommand{\blacksquare}{\mdlgblksquare}
\fi
\usepackage{graphicx}
\usepackage{tabularx}
\usepackage{caption}
\usepackage[normalem]{ulem}
\usepackage{xcolor}
\usepackage[hidelinks,psdextra]{hyperref}
";

const PLAIN_HEADINGS: &str = r"% The headings have no numbers, or have them as words.
\setcounter{secnumdepth}{0}
";

/// The alt text of pictures, which LaTeX before 2021 stops at.
const ALT_TEXT: &str = r"\makeatletter
\ifcsname KV@Gin@alt\endcsname\else\define@key{Gin}{alt}{}\fi
\makeatother
";

/// Words so many times as large as those round them, which bookmarks do not
/// show.
const SIZED: &str = r"\makeatletter
\DeclareRobustCommand{\sized}[2]{{\dimen@=\f@size pt\dimen@=#1\dimen@
  \fontsize{\dimen@}{1.2\dimen@}\selectfont #2}}
\makeatother
\pdfstringdefDisableCommands{\def\sized#1#2{#2}}
";

/// Highlighted words, which go on to the next line as underlined ones do.
const HIGHLIGHT: &str = r"\makeatletter
\newcommand{\hl}{\bgroup\markoverwith{\textcolor{yellow}{\rule[-.5ex]{2pt}{2.5ex}}}\ULon}
\makeatother
";
