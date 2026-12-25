// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of headings, figures and tables in a Word document, which are
//! Word's own, so they keep up when someone adds a section or a figure there.
//! So do the places that point to them. Word cannot count in every way that
//! Typst can. Where it would come to other numbers than the pages have, they
//! are written out as words.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use typst::foundations::{NativeElement, StyleChain};
use typst::introspection::Introspector;
use typst::model::{FigureElem, HeadingElem, Numbering, NumberingPattern};
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::docx_contents::{FIELD_END, field_start, level};
use crate::dom::{attr, escape, tag, text_of};

/// Word has a style for each of these levels.
const LEVELS: usize = 5;

/// A number that Word is to count.
#[derive(Clone)]
pub(crate) enum Counted {
    Heading {
        /// Which of the ways of counting it follows.
        way: usize,
        level: usize,
        /// How many letters at its start are the number.
        letters: usize,
    },
    Caption {
        /// Its place among all captions, for a name.
        place: usize,
        /// "Figure" or "Table", and the space after it.
        name: String,
        number: String,
    },
}

/// What a link can point to.
enum Target {
    /// The number as the text has it, with no full stop.
    Heading(String),
    Caption {
        place: usize,
        name: String,
        number: String,
    },
}

#[derive(Default)]
pub(crate) struct Numbers {
    /// By the place of the element in memory, which stays the same while the
    /// file is written.
    counted: HashMap<*const HtmlElement, Counted>,
    targets: HashMap<String, Target>,
    ways: Vec<NumberingPattern>,
}

impl Numbers {
    pub(crate) fn of(document: &HtmlDocument) -> Self {
        let mut found = Found::default();
        found.look(document.root(), None);
        let mut out = Self::default();
        if out.headings(document, &found.headings).is_none() {
            out = Self::default();
        }
        out.captions(document, &found.captions);
        out
    }

    /// Reads the headings, or answers `None` when Word would number one of
    /// them otherwise.
    fn headings(&mut self, document: &HtmlDocument, found: &[&HtmlElement]) -> Option<()> {
        let plain = StyleChain::default();
        let all = document.introspector().query(&HeadingElem::ELEM.select());
        if all.len() != found.len() {
            return None;
        }
        let mut counts: Vec<[u64; LEVELS]> = Vec::new();
        for (heading, el) in all.iter().zip(found) {
            let heading = heading.to_packed::<HeadingElem>()?;
            let at = level(el)?;
            if heading.resolve_level(plain).get() != at {
                return None;
            }
            let pattern = match heading.numbering.get_ref(plain) {
                None => continue,
                Some(Numbering::Pattern(pattern)) => pattern,
                Some(Numbering::Func(_)) => return None,
            };
            let way = match self.ways.iter().position(|w| w == pattern) {
                Some(way) => way,
                None => {
                    in_word(pattern, LEVELS)?;
                    self.ways.push(pattern.clone());
                    counts.push([0; LEVELS]);
                    self.ways.len() - 1
                }
            };
            let count = &mut counts[way];
            count[at - 1] += 1;
            count[at..].fill(0);
            // Word starts a level that was passed over at one.
            if count[..at].contains(&0) {
                return None;
            }
            let number = pattern.apply(None, &count[..at]).ok()?;
            let words = text_of(el);
            let rest = words.strip_prefix(number.as_str())?;
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
                return None;
            }
            let letters = words.chars().count() - rest.trim_start().chars().count();
            let counted = Counted::Heading {
                way,
                level: at - 1,
                letters,
            };
            self.counted.insert(std::ptr::from_ref(*el), counted);
            if let (Some(id), Numbering::Pattern(trimmed)) = (
                attr(el, "id"),
                Numbering::Pattern(pattern.clone()).trimmed(),
            ) {
                let number = trimmed.apply(None, &count[..at]).ok()?;
                self.targets
                    .insert(id.to_owned(), Target::Heading(number.into()));
            }
        }
        Some(())
    }

    /// Reads the captions. Those with a name such as "Figure" are counted
    /// when all of them go one, two, three.
    fn captions(&mut self, document: &HtmlDocument, found: &[(Option<&str>, &HtmlElement)]) {
        let plain = without_numbers(document);
        let read: Vec<_> = found.iter().map(|(_, el)| label(el, &plain)).collect();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut odd = HashSet::new();
        for (name, number) in read.iter().flatten() {
            let count = counts.entry(name).or_default();
            *count += 1;
            if count.to_string() != *number {
                odd.insert(name.clone());
            }
        }
        for (place, ((id, el), read)) in found.iter().zip(&read).enumerate() {
            let Some((name, number)) = read.clone().filter(|(name, _)| !odd.contains(name)) else {
                continue;
            };
            if let Some(id) = id {
                let target = Target::Caption {
                    place,
                    name: name.clone(),
                    number: number.clone(),
                };
                self.targets.insert((*id).to_owned(), target);
            }
            let counted = Counted::Caption {
                place,
                name,
                number,
            };
            self.counted.insert(std::ptr::from_ref(*el), counted);
        }
    }

    pub(crate) fn counted(&self, el: &HtmlElement) -> Option<Counted> {
        self.counted.get(&std::ptr::from_ref(el)).cloned()
    }

    /// How many ways of counting there are. Each has one of Word's numbered
    /// lists to itself, before those of the document.
    pub(crate) fn ways(&self) -> usize {
        self.ways.len()
    }

    /// The field that lists the captions the ids in `listed` are of, when
    /// they are all of those with one name.
    pub(crate) fn lists(&self, listed: &[(usize, Option<&str>)]) -> Option<String> {
        let mut names = listed
            .iter()
            .map(|(_, id)| match self.targets.get((*id)?)? {
                Target::Caption { name, .. } => Some(name),
                Target::Heading(_) => None,
            });
        let name = names.next()??;
        if !names.all(|n| n == Some(name)) {
            return None;
        }
        let every = |c: &&Counted| matches!(c, Counted::Caption { name: n, .. } if n == name);
        let all = self.counted.values().filter(every).count();
        (all == listed.len()).then(|| format!("TOC \\h \\z \\c &quot;{}&quot;", sequence(name)))
    }

    /// A link that says `words` and leads to `id`, as the words before the
    /// number, the start of the field for the number, and what it shows.
    pub(crate) fn pointer<'a>(
        &self,
        id: &str,
        words: &'a str,
        bookmark: Option<&String>,
    ) -> Option<(&'a str, String, &'a str)> {
        let (before, shown, what) = match self.targets.get(id)? {
            Target::Heading(number) => {
                let before = words.strip_suffix(number.as_str())?;
                if before.ends_with(char::is_alphanumeric) || before.ends_with('.') {
                    return None;
                }
                let shown = &words[before.len()..];
                (before, shown, format!("REF {} \\r \\h", bookmark?))
            }
            Target::Caption {
                place,
                name,
                number,
            } => match words.strip_prefix(name.as_str()) {
                Some(rest) if rest == number => ("", words, format!("REF {} \\h", whole(*place))),
                _ if words == number => ("", words, format!("REF {} \\h", only(*place))),
                _ => return None,
            },
        };
        Some((before, field_start(&what), shown))
    }

    /// The ways of counting for numbering.xml, from the id `first` on.
    pub(crate) fn abstracts(&self, first: usize) -> String {
        let mut out = String::new();
        for (way, pattern) in self.ways.iter().enumerate() {
            let _ = write!(
                out,
                "<w:abstractNum w:abstractNumId=\"{}\"><w:multiLevelType w:val=\"multilevel\"/>",
                first + way
            );
            let levels = in_word(pattern, 9).unwrap_or_default();
            for (n, (format, text)) in levels.iter().enumerate() {
                // The first way is that of the heading styles themselves.
                let style = match way == 0 && n < LEVELS {
                    true => format!("<w:pStyle w:val=\"Heading{}\"/>", n + 1),
                    false => String::new(),
                };
                let _ = write!(
                    out,
                    "<w:lvl w:ilvl=\"{n}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/>{style}<w:suff w:val=\"space\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"0\" w:firstLine=\"0\"/></w:pPr></w:lvl>",
                    escape(text)
                );
            }
            out.push_str("</w:abstractNum>");
        }
        out
    }

    /// `styles` with numbers in the heading styles.
    pub(crate) fn in_styles(&self, mut styles: String) -> String {
        if self.ways.is_empty() {
            return styles;
        }
        for n in 1..=LEVELS {
            let name = format!("w:styleId=\"Heading{n}\"");
            let after = "<w:keepNext/>";
            let place = styles
                .find(&name)
                .and_then(|at| Some(at + styles[at..].find(after)? + after.len()));
            if let Some(place) = place {
                let level = n - 1;
                styles.insert_str(
                    place,
                    &format!(
                        "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"1\"/></w:numPr>"
                    ),
                );
            }
        }
        styles
    }
}

/// The start of a caption: its name and number, and the bookmarks that the
/// places pointing to it use.
pub(crate) fn caption(place: usize, name: &str, number: &str) -> String {
    let run = |words: &str| {
        format!(
            "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            escape(words)
        )
    };
    // Far from the ids of the other bookmarks, which count up from one.
    let id = 1_000_000 + 2 * place;
    format!(
        "<w:bookmarkStart w:id=\"{id}\" w:name=\"{}\"/>{}<w:bookmarkStart w:id=\"{}\" w:name=\"{}\"/>{}{}{FIELD_END}<w:bookmarkEnd w:id=\"{}\"/><w:bookmarkEnd w:id=\"{id}\"/>",
        whole(place),
        run(name),
        id + 1,
        only(place),
        field_start(&format!("SEQ {} \\* ARABIC", sequence(name))),
        run(number),
        id + 1,
    )
}

/// The bookmark on a caption's name and number. Word hides one that starts
/// like this.
fn whole(place: usize) -> String {
    format!("_Ref_Caption_{}", place + 1)
}

/// The bookmark on the number alone.
fn only(place: usize) -> String {
    format!("_Ref_Number_{}", place + 1)
}

/// What Word calls the captions with this name.
fn sequence(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    escape(&words.join("_"))
}

/// The captions of figures that have no number, for a figure can be called
/// "Phase 1" by its caption alone.
fn without_numbers(document: &HtmlDocument) -> Vec<String> {
    let styles = StyleChain::default();
    let all = document.introspector().query(&FigureElem::ELEM.select());
    all.iter()
        .filter_map(|f| f.to_packed::<FigureElem>())
        .filter(|f| f.numbering.get_ref(styles).is_none())
        .filter_map(|f| f.caption.get_cloned(styles))
        .map(|c| letters_of(&c.body.plain_text()))
        .collect()
}

/// The letters and digits in `words`. Quotation marks and spaces are not the
/// same in a document and on the page.
fn letters_of(words: &str) -> String {
    words.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The name and number at the start of a caption, such as "Figure " and "1".
/// They have to be plain words, as only those can be a field, and not those
/// of a caption in `plain`, which has no number.
fn label(caption: &HtmlElement, plain: &[String]) -> Option<(String, String)> {
    let mut words = String::new();
    for node in &caption.children {
        match node {
            HtmlNode::Text(text, _) => words.push_str(text),
            HtmlNode::Element(_) => break,
            _ => {}
        }
    }
    let start = letters_of(&words);
    if plain.iter().any(|p| p.starts_with(&start)) {
        return None;
    }
    let at = words.find(|c: char| c.is_ascii_digit())?;
    let (name, rest) = words.split_at(at);
    let end = rest.find(|c: char| !c.is_ascii_digit());
    let (number, rest) = rest.split_at(end.unwrap_or(rest.len()));
    let letters = |c: char| c.is_alphabetic() || c == ' ' || c == '\u{a0}';
    let named = name.starts_with(char::is_alphabetic) && name.chars().all(letters);
    // "1.2" counts within a chapter.
    let whole = !rest.starts_with(char::is_alphanumeric)
        && !(rest.starts_with(['.', '-']) && rest[1..].starts_with(char::is_alphanumeric));
    (named && name.ends_with([' ', '\u{a0}']) && whole)
        .then(|| (name.to_owned(), number.to_owned()))
}

/// How Word writes the first `levels` levels of `pattern`: the kind of each
/// number, and what stands around them all.
fn in_word(pattern: &NumberingPattern, levels: usize) -> Option<Vec<(&'static str, String)>> {
    let last = pattern.pieces.last()?;
    let mut text = String::new();
    let mut out = Vec::new();
    for n in 0..levels {
        let (prefix, system) = pattern.pieces.get(n).unwrap_or(last);
        let between = match n >= pattern.pieces.len() && prefix.is_empty() {
            true => &pattern.suffix,
            false => prefix,
        };
        let format = match system.shorthand()? {
            "1" => "decimal",
            "a" => "lowerLetter",
            "A" => "upperLetter",
            "i" => "lowerRoman",
            "I" => "upperRoman",
            _ => return None,
        };
        // Word reads a number after it.
        if between.contains('%') || pattern.suffix.contains('%') {
            return None;
        }
        let _ = write!(text, "{between}%{}", n + 1);
        out.push((format, format!("{text}{}", pattern.suffix)));
    }
    Some(out)
}

#[derive(Default)]
struct Found<'a> {
    headings: Vec<&'a HtmlElement>,
    /// Each caption, with the id of its figure.
    captions: Vec<(Option<&'a str>, &'a HtmlElement)>,
}

impl<'a> Found<'a> {
    fn look(&mut self, el: &'a HtmlElement, figure: Option<&'a str>) {
        for child in &el.children {
            let HtmlNode::Element(e) = child else {
                continue;
            };
            if level(e).is_some() {
                self.headings.push(e);
            }
            let name = tag(e);
            let figure = match name.as_str() {
                "figure" => attr(e, "id"),
                _ => figure,
            };
            if name == "figcaption" {
                self.captions.push((figure, e));
            }
            self.look(e, figure);
        }
    }
}
