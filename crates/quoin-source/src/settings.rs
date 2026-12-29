//! A document's own settings as a form (#124): its title and author, paper
//! and margins, language and text size. They live in `#set document(..)`,
//! `#set page(..)` and `#set text(..)` rules at the top level, and changing
//! one rewrites one argument of one rule, or adds the rule after the others.

use crate::LIGHT_WORDS;
use std::collections::BTreeMap;
use std::ops::Range;

use serde::Serialize;
use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::{Document, EditError, Patch, count_errors};

/// The settings the form shows, as written in the source. Strings are
/// read out of their quotes; other values (sizes, margins) stay as Typst.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    /// Whether the paper lies on its side, as Typst (#277).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flipped: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    /// How headings are numbered, as a Typst value such as `"1.1"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headings: Option<String>,
    /// The text's font, the first where there is a list (#275).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// The headings' font, where they have one of their own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_font: Option<String>,
    /// Whether other Typst than a name, such as a variable, says which font.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub font_by_hand: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub heading_font_by_hand: bool,
    /// The sign of every bulleted list, as Typst has it: `[–]` (#493).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bullet: Option<String>,
    /// The colour of every heading and of the title, as Typst has it (#486).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_fill: Option<String>,
    /// The space between lines, and between paragraphs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leading: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spacing: Option<String>,
    /// How far in the first line of a paragraph starts (#374), as Typst.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent: Option<String>,
    /// Whether both edges of the text line up, as Typst.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub justify: Option<String>,
    /// Whether long words are broken at the ends of lines, as Typst. Left
    /// out, they are where both edges line up (issue #458).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hyphenate: Option<String>,
    /// The colour of the pages, as Typst (issue #458).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// How many columns the text is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<String>,
    /// How the lines are numbered, as a Typst value such as `"1"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<String>,
    /// `true` where each main heading starts a page (issue #383), and `right`
    /// where that is one on the right (issue #445).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapters: Option<String>,
    /// Whether each main heading has a line under it (issue #507).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ruled: bool,
    /// Whether the captions of tables are above them (issue #554).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub captions_above: bool,
    /// Whether the words of a dark cell are white (issue #549).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub light: bool,
    /// Where the title stands, `left`, `center` or `right`, if not where lines
    /// start (issue #430).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_side: Option<String>,
    /// The same for the headings of each level that say (issue #438).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub heading_sides: BTreeMap<u8, String>,
}

/// `#show heading: set text(..)`, by the name the form gives that rule.
pub(crate) const HEADING_TEXT: &str = "heading text";

/// Lets a reference to a heading that has no number read as the heading's
/// words (#215). Typst itself stops there. A heading that refers to itself
/// would never end, so the words leave that out.
const PLAIN_REFERENCES: &str = "#show ref: it => if it.form == \"normal\" and it.element != none and it.element.func() == heading and it.element.numbering == none { link(it.target, { show ref.where(target: it.target): none; it.element.body }) } else { it }\n";
/// How that rule starts, also as older documents have it.
const PLAIN_REFERENCES_START: &str = "#show ref: it => if it.form == \"normal\" and it.element != none and it.element.func() == heading and it.element.numbering == none { link(it.target, ";

/// Typst also stops at a reference to an equation without a number.
const NUMBER_EQUATIONS: &str = "#set math.equation(numbering: \"(1)\")\n";

/// Has each main heading start a page, with the titles of the lists of
/// contents and of works.
pub const CHAPTERS: &str = "#show heading.where(level: 1): it => pagebreak(weak: true) + it\n";

/// The same with pages that are on the right of an open book.
pub const CHAPTERS_RIGHT: &str =
    "#show heading.where(level: 1): it => pagebreak(weak: true, to: \"odd\") + it\n";

/// Those two rules, by what the form calls them.
const PAGES_STARTED: [(&str, &str); 2] = [("true", CHAPTERS), ("right", CHAPTERS_RIGHT)];

/// The name the form gives that rule, which has no arguments.
const STARTS_PAGE: (&str, &str) = ("chapters", "start a page");

/// Draws a line under each main heading, as wide as the text (#507).
pub const HEADING_LINES: &str = "#show heading.where(level: 1): set block(width: 100%, inset: (bottom: 0.3em), stroke: (bottom: 0.5pt))\n";

/// The name the form gives that rule.
pub(crate) const RULED: (&str, &str) = ("heading", "line under");

/// Puts the caption of each table above it, as Word and most house styles
/// have them (#554).
pub const CAPTIONS_ABOVE: &str =
    "#show figure.where(kind: table): set figure.caption(position: top)\n";

/// The name the form gives that rule.
const ABOVE: (&str, &str) = ("table", "captions above");

/// The side of the title. An `#align` round the title would hide it from the
/// writing, so it is a rule.
const TITLE_SIDE: (&str, &str) = ("title", "align");
const TITLE_ALIGN: (&str, &str) = ("show title: set align(", ")");
const SIDES: [&str; 3] = ["left", "center", "right"];

/// The side of every heading of a level, by the name the form gives it.
const HEADING_SIDES: [&str; 6] = [
    "align 1", "align 2", "align 3", "align 4", "align 5", "align 6",
];

/// What the rule for the headings of `level` starts with, as that for the
/// title does.
pub(crate) fn heading_align(level: u8) -> String {
    format!("show heading.where(level: {level}): set align(")
}

/// The arguments the form may change, by rule.
const ALLOWED: &[(&str, &str)] = &[
    RULED,
    ABOVE,
    ("document", "title"),
    ("document", "author"),
    ("page", "paper"),
    ("page", "margin"),
    ("page", "flipped"),
    ("text", "lang"),
    ("text", "region"),
    ("text", "size"),
    ("heading", "numbering"),
    ("text", "font"),
    (HEADING_TEXT, "font"),
    (HEADING_TEXT, "fill"),
    ("list", "marker"),
    ("par", "leading"),
    ("par", "spacing"),
    ("par", "first-line-indent"),
    ("par", "justify"),
    ("text", "hyphenate"),
    ("page", "fill"),
    ("page", "columns"),
    ("par.line", "numbering"),
    STARTS_PAGE,
    TITLE_SIDE,
];

/// A top-level set rule: where it is, its function, and its arguments.
struct Rule {
    /// From the `#` to the end of the rule.
    range: Range<usize>,
    func: String,
    /// The argument list's `(` and `)`.
    open: usize,
    close: usize,
    /// Named arguments: name, the whole `name: value` range, the value range.
    named: Vec<(String, Range<usize>, Range<usize>)>,
    /// Where the last argument ends, with the comma after it if it has one.
    /// A comment may follow.
    last: Option<(usize, bool)>,
    /// Whether it comes before the document's first words.
    leading: bool,
}

impl Document {
    fn top_rules(&self) -> Vec<Rule> {
        let mut out = Vec::new();
        let mut at = 0;
        let mut hash = None;
        let mut leading = true;
        for child in self.src.root().children() {
            let start = at;
            at += child.len();
            match child.kind() {
                SyntaxKind::Hash => hash = Some(start),
                SyntaxKind::SetRule => {
                    if let Some(rule) = read_rule(child, start, hash.unwrap_or(start)) {
                        out.push(Rule { leading, ..rule });
                    }
                    hash = None;
                }
                SyntaxKind::ShowRule => {
                    if let Some(rule) = heading_text(child, start, hash.unwrap_or(start)) {
                        out.push(Rule { leading, ..rule });
                    }
                    hash = None;
                }
                kind => {
                    hash = None;
                    leading &= kind.is_trivia()
                        || matches!(
                            kind,
                            SyntaxKind::Space
                                | SyntaxKind::Parbreak
                                | SyntaxKind::Semicolon
                                | SyntaxKind::LetBinding
                                | SyntaxKind::ModuleImport
                        );
                }
            }
        }
        out
    }

    /// Whether a rule after the first words names one of `names`, for the
    /// part of the document from there on.
    pub(crate) fn changes_later(&self, func: &str, names: &[&str]) -> bool {
        let rules = self.top_rules();
        // A page break says itself how the numbers look after it.
        let breaks = self.restarts();
        let own = |r: &&Rule| breaks.iter().any(|b| b.0.contains(&r.range.start));
        let mut later = rules
            .iter()
            .filter(|r| r.func == func && !r.leading && !own(r));
        later.any(|r| r.named.iter().any(|(n, ..)| names.contains(&&n[..])))
    }

    /// Each rule that turns the pages after it on their side, `true`, or
    /// upright, `false`. In the `main` file one before the first words is for
    /// the whole document.
    pub fn turns(&self, main: bool) -> Vec<(Range<usize>, bool)> {
        let s = self.src.text();
        let rules = self.top_rules().into_iter();
        rules
            .filter(|r| r.func == "page" && !(main && r.leading))
            .filter_map(|r| {
                let mut named = r.named.iter().rev();
                let (.., value) = named.find(|(n, ..)| n == "flipped")?;
                Some((r.range.clone(), s[value.clone()].parse().ok()?))
            })
            .collect()
    }

    /// What the rule at `range` turns the pages after it to, where that is all
    /// it does and it comes after the first words.
    pub(crate) fn turned_at(&self, range: &Range<usize>) -> Option<bool> {
        let rules = self.top_rules();
        let rule = rules.iter().find(|r| r.range == *range && !r.leading)?;
        let [(name, whole, value)] = &rule.named[..] else {
            return None;
        };
        // Nothing beside it, such as the name of a paper or a comment.
        let alone = self.src.text()[rule.open + 1..rule.close].trim_end_matches([',', ' ']);
        let alone = rule.open + 1 == whole.start && whole.start + alone.len() == whole.end;
        if rule.func != "page" || name != "flipped" || !alone {
            return None;
        }
        self.src.text()[value.clone()].parse().ok()
    }

    /// Whether the headings from before `at` on are lettered, as appendices.
    pub(crate) fn appendices_before(&self, at: usize) -> bool {
        self.letters_from().iter().any(|r| r.end <= at)
    }

    /// The rules that letter the headings after them.
    pub(crate) fn letters_from(&self) -> Vec<Range<usize>> {
        let s = self.src.text();
        let letters = |r: &&Rule| {
            let mut named = r.named.iter();
            r.func == "heading"
                && named.any(|(n, _, v)| n == "numbering" && s[v.clone()].starts_with("\"A"))
        };
        let rules = self.top_rules();
        rules
            .iter()
            .filter(letters)
            .map(|r| r.range.clone())
            .collect()
    }

    /// The value `#set func(name: ..)` gives the whole document, as written.
    pub fn argument(&self, func: &str, name: &str) -> Option<&str> {
        self.top_rules()
            .iter()
            .filter(|r| r.func == func && r.leading)
            .flat_map(|r| &r.named)
            .find(|(n, ..)| n == name)
            .map(|(.., value)| &self.src.text()[value.clone()])
    }

    /// Where the rule is that has each main heading start a page, and what
    /// the form calls it.
    fn chapters(&self) -> Option<(Range<usize>, &'static str)> {
        self.show_rule(|text| {
            let is = |rule: &str| text == rule.trim_start_matches('#').trim_end();
            let found = PAGES_STARTED.iter().find(|(_, rule)| is(rule));
            found.map(|(name, _)| *name)
        })
    }

    /// Where the rule is that draws a line under each main heading.
    pub(crate) fn ruled(&self) -> Option<Range<usize>> {
        self.rule_of(HEADING_LINES)
    }

    /// Where `rule` is, which begins with a `#`, among the document's own.
    fn rule_of(&self, rule: &str) -> Option<Range<usize>> {
        let rule = rule.trim_start_matches('#').trim_end();
        let found = self.show_rule(|text| (text == rule).then_some(()))?;
        Some(found.0)
    }

    /// Where the rule is that sets the side of the title, and which it is.
    fn title_side(&self) -> Option<(Range<usize>, &'static str)> {
        self.side_by(TITLE_ALIGN.0)
    }

    /// Where the rule is that starts with `open`, and the side it sets.
    fn side_by(&self, open: &str) -> Option<(Range<usize>, &'static str)> {
        self.show_rule(|text| {
            let side = text.strip_prefix(open)?;
            let side = side.strip_suffix(TITLE_ALIGN.1)?.trim();
            SIDES.into_iter().find(|s| *s == side)
        })
    }

    /// The first show rule of the document that `reads` makes something of,
    /// from its `#`.
    fn show_rule<T>(&self, reads: impl Fn(&str) -> Option<T>) -> Option<(Range<usize>, T)> {
        let mut at = 0;
        self.src.root().children().find_map(|child| {
            let start = at;
            at += child.len();
            let rule = (child.kind() == SyntaxKind::ShowRule).then(|| child.full_text())?;
            Some((start - 1..start + child.len(), reads(&rule)?))
        })
    }

    /// Patch to take out the rule at `range`, with its line.
    fn without_rule(&self, range: Range<usize>) -> Patch {
        let end = range.end + usize::from(self.src.text()[range.end..].starts_with('\n'));
        Patch {
            range: range.start..end,
            text: String::new(),
        }
    }

    /// Patch to set the title to `side`, or back to where lines start.
    pub(crate) fn set_title_side(&self, side: Option<&str>) -> Result<Patch, EditError> {
        if !self.title_names_typsts() {
            return Err(EditError::WrongKind);
        }
        self.set_side_by(TITLE_ALIGN.0, side)
    }

    /// Patch to have the rule that starts with `open` set `side`, or to take
    /// it out.
    pub(crate) fn set_side_by(&self, open: &str, side: Option<&str>) -> Result<Patch, EditError> {
        if side.is_some_and(|s| !SIDES.contains(&s)) {
            return Err(EditError::WrongKind);
        }
        let rule = |side: &str| format!("#{open}{side}{}", TITLE_ALIGN.1);
        Ok(match (side, self.side_by(open)) {
            (Some(side), None) => self.settings_patch(rule(side) + "\n"),
            (Some(side), Some((range, _))) => Patch {
                range,
                text: rule(side),
            },
            (None, Some((range, _))) => self.without_rule(range),
            (None, None) => return Err(EditError::WrongKind),
        })
    }

    /// The document's settings, from its first rule of each kind that
    /// names them.
    pub fn doc_settings(&self) -> DocSettings {
        let s = self.src.text();
        let mut d = DocSettings {
            chapters: self.chapters().map(|(_, name)| name.to_string()),
            ruled: self.ruled().is_some(),
            captions_above: self.rule_of(CAPTIONS_ABOVE).is_some(),
            light: self.source().contains(LIGHT_WORDS.trim_end()),
            title_side: self.title_side().map(|(_, side)| side.into()),
            heading_sides: (1..=6)
                .filter_map(|n| Some((n, self.side_by(&heading_align(n))?.1.into())))
                .collect(),
            ..DocSettings::default()
        };
        let mut size = [None, None];
        for rule in self.top_rules() {
            for (name, _, value) in &rule.named {
                let raw = &s[value.clone()];
                let text = unquote(raw);
                let slot = match (rule.func.as_str(), name.as_str()) {
                    ("document", "title") => (&mut d.title, text),
                    ("document", "author") => (&mut d.author, text),
                    ("page", "paper") => (&mut d.paper, text),
                    ("page", "width") => (&mut size[0], Some(raw.to_string())),
                    ("page", "height") => (&mut size[1], Some(raw.to_string())),
                    ("page", "margin") => (&mut d.margin, Some(raw.to_string())),
                    // One further down turns the pages from there on.
                    ("page", "flipped") if rule.leading => (&mut d.flipped, Some(raw.to_string())),
                    ("text", "lang") => (&mut d.lang, text),
                    ("text", "region") => (&mut d.region, text),
                    ("text", "size") => (&mut d.size, Some(raw.to_string())),
                    ("heading", "numbering") if rule.leading && raw != "none" => {
                        (&mut d.headings, Some(raw.to_string()))
                    }
                    // One further down is for a part of the document.
                    ("text", "font") if rule.leading => {
                        d.font_by_hand |= d.font.is_none() && first_font(raw).is_none();
                        (&mut d.font, first_font(raw))
                    }
                    (HEADING_TEXT, "font") if rule.leading => {
                        d.heading_font_by_hand |=
                            d.heading_font.is_none() && first_font(raw).is_none();
                        (&mut d.heading_font, first_font(raw))
                    }
                    (HEADING_TEXT, "fill") if rule.leading => {
                        (&mut d.heading_fill, Some(raw.to_string()))
                    }
                    ("list", "marker") if rule.leading => (&mut d.bullet, Some(raw.to_string())),
                    ("par", "leading") if rule.leading => (&mut d.leading, Some(raw.to_string())),
                    ("par", "spacing") if rule.leading => (&mut d.spacing, Some(raw.to_string())),
                    ("par", "first-line-indent") if rule.leading => {
                        (&mut d.indent, Some(raw.to_string()))
                    }
                    ("par", "justify") if rule.leading => (&mut d.justify, Some(raw.to_string())),
                    ("text", "hyphenate") if rule.leading && raw != "auto" => {
                        (&mut d.hyphenate, Some(raw.to_string()))
                    }
                    ("page", "fill") if rule.leading && !matches!(raw, "none" | "auto") => {
                        (&mut d.fill, Some(raw.to_string()))
                    }
                    ("page", "columns") if rule.leading => (&mut d.columns, Some(raw.to_string())),
                    ("par.line", "numbering") if rule.leading && raw != "none" => {
                        (&mut d.lines, Some(raw.to_string()))
                    }
                    _ => continue,
                };
                if slot.0.is_none() {
                    *slot.0 = slot.1;
                }
            }
        }
        if let [Some(width), Some(height)] = size {
            d.paper = Some(format!("({width}, {height})"));
        }
        d
    }

    /// Patch to set `name` of `#set func(..)` to the Typst `value`, or take
    /// it out with `None`. Apply it with [`Document::apply_locked`]: set
    /// rules are locked in the visual editor.
    pub fn set_doc_setting(
        &self,
        func: &str,
        name: &str,
        value: Option<&str>,
    ) -> Result<Patch, EditError> {
        let level = HEADING_SIDES.iter().position(|n| *n == name);
        if let Some(level) = level.filter(|_| func == "heading") {
            return self.set_side_by(&heading_align(level as u8 + 1), value);
        }
        if !ALLOWED.contains(&(func, name)) {
            return Err(EditError::WrongKind);
        }
        if (func, name) == STARTS_PAGE {
            let rule = |name| PAGES_STARTED.iter().find(|(n, _)| *n == name);
            return match (value, self.chapters()) {
                (None, Some((range, _))) => Ok(self.without_rule(range)),
                (Some(name), now) if now.as_ref().is_none_or(|(_, n)| *n != name) => {
                    let (_, rule) = rule(name).ok_or(EditError::WrongKind)?;
                    Ok(match now {
                        Some((range, _)) => Patch {
                            range,
                            text: rule.trim_end().to_string(),
                        },
                        None => self.settings_patch((*rule).to_string()),
                    })
                }
                _ => Err(EditError::WrongKind),
            };
        }
        let whole = [(RULED, HEADING_LINES), (ABOVE, CAPTIONS_ABOVE)];
        if let Some((_, rule)) = whole.iter().find(|(name_of, _)| *name_of == (func, name)) {
            return match (value, self.rule_of(rule)) {
                (None, Some(range)) => Ok(self.without_rule(range)),
                (Some("true"), None) => Ok(self.settings_patch((*rule).to_string())),
                _ => Err(EditError::WrongKind),
            };
        }
        if (func, name) == TITLE_SIDE {
            return self.set_title_side(value);
        }
        if (func, name) == ("page", "columns") {
            return self.set_columns(value);
        }
        if (func, name) == PAPER {
            return self.set_paper(value);
        }
        // Headings that change their numbers part way are an appendix.
        let whole = matches!(func, "heading" | HEADING_TEXT | "par" | "par.line")
            || matches!(name, "font" | "flipped" | "hyphenate" | "fill");
        self.argument_patch(func, name, value, whole)
    }

    /// Patch to have the pages be of a known paper, or `(width, height)` as
    /// those of a label are (#450).
    fn set_paper(&self, value: Option<&str>) -> Result<Patch, EditError> {
        let size = value.filter(|v| v.starts_with('('));
        let size = size.map(|v| sides(v).ok_or(EditError::BreaksSyntax));
        let size = size.transpose()?;
        let [paper, width, height] = match size {
            Some([width, height]) => [None, Some(width), Some(height)],
            None => [value, None, None],
        };
        let old = self.source();
        let mut doc = Document::open(old, self.config.clone());
        for (name, value) in [("width", width), ("height", height), ("paper", paper)] {
            if value.is_none() && doc.argument("page", name).is_none() {
                continue;
            }
            let patch = doc.argument_patch("page", name, value, false)?;
            doc.apply_locked(&patch)?;
        }
        if doc.source() == old {
            return Err(EditError::OutOfBounds);
        }
        Ok(self.whole_rules(doc.source()))
    }

    /// Patch to set or take out one argument of `#set func(..)`. With
    /// `whole`, a rule after the first words is left alone: it is for a part
    /// of the document.
    pub(crate) fn argument_patch(
        &self,
        func: &str,
        name: &str,
        value: Option<&str>,
        whole: bool,
    ) -> Result<Patch, EditError> {
        let patch = self.doc_setting_patch(func, name, value, whole)?;
        // A change inside a locked rule replaces the whole rule, as the
        // locked-Typst panel does.
        let s = self.src.text();
        let whole = self.locked_ranges().into_iter().find(|r| {
            r.start <= patch.range.start && patch.range.end <= r.end && r.start < patch.range.end
        });
        Ok(match whole {
            Some(r) => Patch {
                text: format!(
                    "{}{}{}",
                    &s[r.start..patch.range.start],
                    patch.text,
                    &s[patch.range.end..r.end]
                ),
                range: r,
            },
            None => patch,
        })
    }

    fn doc_setting_patch(
        &self,
        func: &str,
        name: &str,
        value: Option<&str>,
        whole: bool,
    ) -> Result<Patch, EditError> {
        if let Some(v) = value {
            let code = typst_syntax::parse_code(v);
            let exprs = code.children().filter(|c| !c.kind().is_trivia()).count();
            if exprs != 1 || count_errors(&code) > 0 {
                return Err(EditError::BreaksSyntax);
            }
        }
        let s = self.src.text();
        let rules = self.top_rules();
        let named = rules
            .iter()
            .filter(|r| r.func == func && (r.leading || !whole))
            .find(|r| r.named.iter().any(|(n, ..)| n == name));
        if let Some(rule) = named {
            let (_, whole, value_range) = rule.named.iter().find(|(n, ..)| n == name).unwrap();
            return Ok(match value {
                Some(v) => Patch {
                    range: value_range.clone(),
                    text: v.to_string(),
                },
                None => {
                    // Take the argument out with the comma and space after
                    // it, or before it when it is the last.
                    let after = &s[whole.end..rule.close];
                    let trimmed = after.trim_start_matches([',', ' ', '\n']);
                    if !trimmed.is_empty() {
                        Patch {
                            range: whole.start..rule.close - trimmed.len(),
                            text: String::new(),
                        }
                    } else {
                        let before =
                            s[rule.open + 1..whole.start].trim_end_matches([',', ' ', '\n']);
                        Patch {
                            range: rule.open + 1 + before.len()..whole.end,
                            text: String::new(),
                        }
                    }
                }
            });
        }
        let Some(v) = value else {
            return Err(EditError::OutOfBounds);
        };
        // One further down starts a part of the document, so it is no place
        // for what the whole document is to have.
        let first = rules.iter().find(|r| r.func == func && r.leading);
        if let Some(rule) = first {
            // After the last argument, and not in a comment that follows it.
            let (at, sep) = match rule.last {
                Some((at, true)) => (at, " "),
                Some((at, false)) => (at, ", "),
                None => (rule.open + 1, ""),
            };
            return Ok(Patch {
                range: at..at,
                text: format!("{sep}{name}: {v}"),
            });
        }
        let line = match func {
            HEADING_TEXT if self.title_names_typsts() => {
                format!("#show {HEADINGS}: set text({name}: {v})\n")
            }
            HEADING_TEXT => format!("#show heading: set text({name}: {v})\n"),
            _ => format!("#set {func}({name}: {v})\n"),
        };
        Ok(self.rule_patch(&rules, line))
    }

    /// Patch for what a reference to a `kind` of thing needs before Typst
    /// can print it, or nothing where the document has it.
    pub fn ready_references(&self, kind: &str) -> Option<Patch> {
        let rules = self.top_rules();
        let line = match kind {
            // Whatever else is said of headings and references: some may
            // have no number further on, and this lets all others by.
            "heading" if !self.source().contains(PLAIN_REFERENCES_START) => PLAIN_REFERENCES,
            "equation" => match self.argument("math.equation", "numbering") {
                None => NUMBER_EQUATIONS,
                Some("none") => {
                    let one = Some("\"(1)\"");
                    return self
                        .argument_patch("math.equation", "numbering", one, true)
                        .ok();
                }
                Some(_) => return None,
            },
            "item" => return self.ready_items(),
            "page" => return self.ready_pages(),
            _ => return None,
        };
        Some(self.rule_patch(&rules, line.to_string()))
    }

    /// Patch that lets long tables in figures go on over the pages, or
    /// nothing where the document says so already.
    pub fn long_tables(&self) -> Option<Patch> {
        let there = self.source().contains(LONG_TABLES.trim_end());
        (!there).then(|| self.settings_patch(LONG_TABLES.to_string()))
    }

    /// Patch that says the document is in English, as Typst has it when
    /// nothing is said. Without it Typst takes the language of the first
    /// words that say one for the whole document's (issue #497), so it is
    /// needed only where some do.
    pub fn says_language(&self) -> Option<Patch> {
        let words = self.source().contains("#text(lang: ");
        let said = !words || self.argument("text", "lang").is_some();
        let english = || self.set_doc_setting("text", "lang", Some("\"en\""));
        (!said).then(english)?.ok()
    }

    /// Patch that has the words of dark cells be white, where the document
    /// does not have that yet.
    pub fn lightens_cells(&self) -> Option<Patch> {
        let has = self.source().contains(LIGHT_WORDS.trim_end());
        (!has).then(|| self.settings_patch(LIGHT_WORDS.to_string()))
    }

    /// Patch that adds the rule `line` to the others.
    pub(crate) fn settings_patch(&self, line: String) -> Patch {
        self.rule_patch(&self.top_rules(), line)
    }

    /// Patch that adds the rule `line` after the last one before the words,
    /// or at the start.
    fn rule_patch(&self, rules: &[Rule], line: String) -> Patch {
        let s = self.src.text();
        match rules.iter().rfind(|r| r.leading) {
            Some(last) => {
                let end = s[last.range.end..]
                    .find('\n')
                    .map_or(s.len(), |i| last.range.end + i + 1);
                let text = if end == s.len() && !s.ends_with('\n') {
                    format!("\n{line}")
                } else {
                    line
                };
                Patch {
                    range: end..end,
                    text,
                }
            }
            None => Patch {
                range: 0..0,
                text: format!("{line}\n"),
            },
        }
    }
}

/// The setting that says how large the pages are.
const PAPER: (&str, &str) = ("page", "paper");

/// Across and down, of a size such as `(63.5mm, 38.1mm)`.
fn sides(size: &str) -> Option<[&str; 2]> {
    let inside = size.strip_prefix('(')?.strip_suffix(')')?;
    let (width, height) = inside.split_once(',')?;
    let sides = [width.trim(), height.trim()];
    let length = |s: &&str| {
        let number = ["mm", "cm", "in", "pt"]
            .iter()
            .find_map(|u| s.strip_suffix(u));
        number.is_some_and(|n| n.parse::<f64>().is_ok_and(|n| n > 0.0))
    };
    sides.iter().all(length).then_some(sides)
}

/// Has a table in a figure go on over the pages when it is more than half
/// a page high. Typst keeps every figure on one page, and a table too long
/// for that would lose its last rows. A short one stays in one piece.
pub const LONG_TABLES: &str = "#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }\n";

/// Every heading and the title, as a show rule names them.
const HEADINGS: &str = "selector(heading).or(title)";

/// The set rule in `#show heading: set text(..)`, for every heading alike,
/// with or without the title.
fn heading_text(node: &SyntaxNode, start: usize, hash: usize) -> Option<Rule> {
    let mut at = start;
    let mut of_headings = false;
    for child in node.children() {
        let here = at;
        at += child.len();
        match child.kind() {
            SyntaxKind::Ident => of_headings = child.leaf_text() == "heading",
            SyntaxKind::FuncCall => of_headings = child.full_text() == HEADINGS,
            SyntaxKind::SetRule if of_headings => {
                let rule = read_rule(child, here, hash)?;
                return (rule.func == "text").then(|| Rule {
                    func: HEADING_TEXT.into(),
                    ..rule
                });
            }
            _ => {}
        }
    }
    None
}

/// The name of the first of the fonts in a `font` argument, where it is names.
fn first_font(raw: &str) -> Option<String> {
    let inner = raw.trim().strip_prefix('(').unwrap_or(raw).trim();
    let end = inner
        .get(1..)
        .and_then(|rest| rest.find('"'))
        .map_or(0, |i| i + 2);
    unquote(&inner[..end])
}

fn read_rule(node: &SyntaxNode, start: usize, hash: usize) -> Option<Rule> {
    let mut at = start;
    let mut func = None;
    let mut rule = None;
    for child in node.children() {
        let here = at;
        at += child.len();
        match child.kind() {
            SyntaxKind::Ident if func.is_none() => func = Some(child.leaf_text().to_string()),
            SyntaxKind::FieldAccess if func.is_none() => {
                func = Some(child.full_text().to_string());
            }
            SyntaxKind::Args => {
                let mut open = None;
                let mut close = None;
                let mut named = Vec::new();
                let mut last = None;
                let mut a = here;
                for arg in child.children() {
                    let s = a;
                    a += arg.len();
                    match arg.kind() {
                        SyntaxKind::LeftParen | SyntaxKind::RightParen => {}
                        k if k.is_trivia() => {}
                        k => last = Some((a, k == SyntaxKind::Comma)),
                    }
                    match arg.kind() {
                        SyntaxKind::LeftParen => open = Some(s),
                        SyntaxKind::RightParen => close = Some(s),
                        SyntaxKind::Named => {
                            let mut b = s;
                            let mut name = None;
                            let mut value = None;
                            for part in arg.children() {
                                let p = b;
                                b += part.len();
                                match part.kind() {
                                    SyntaxKind::Ident if name.is_none() => {
                                        name = Some(part.leaf_text().to_string())
                                    }
                                    k if !k.is_trivia()
                                        && k != SyntaxKind::Colon
                                        && name.is_some() =>
                                    {
                                        value = Some(p..b)
                                    }
                                    _ => {}
                                }
                            }
                            if let (Some(n), Some(v)) = (name, value) {
                                named.push((n, s..a, v));
                            }
                        }
                        _ => {}
                    }
                }
                rule = Some((open?, close?, named, last));
            }
            _ => {}
        }
    }
    let (open, close, named, last) = rule?;
    Some(Rule {
        range: hash..at,
        func: func?,
        open,
        close,
        named,
        last,
        leading: false,
    })
}

/// The text of a plain string literal, or `None` for anything else.
pub(crate) fn unquote(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// `text` as a Typst string literal.
pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
