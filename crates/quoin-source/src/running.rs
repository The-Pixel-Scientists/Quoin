//! What runs along the top and bottom of every page (#197): the page number
//! and plain words for the header and the footer, as `#set page(..)` has
//! them.
//!
//! Typst draws the number by itself only where the document says nothing of
//! that edge, so words beside a number carry the number with them. The few
//! ways [`edge`] writes that are the ones read back; any other header or
//! footer is the document's own, and stays as it was written.

use serde::{Deserialize, Serialize};
use typst_syntax::{SyntaxKind, SyntaxNode, ast};

use crate::settings::unquote;
use crate::{Document, EditError, Patch, escape_markup, string_literal};

/// Where across the page the number is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    #[default]
    Center,
    Right,
}

/// A line round every page, a centimetre in from the edge of the paper
/// (issue #428).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frame {
    Thin,
    Thick,
    Double,
}

impl Frame {
    /// Every kind there is.
    pub const ALL: [Self; 3] = [Self::Thin, Self::Thick, Self::Double];

    /// How thick each line is, in points.
    pub fn stroke(self) -> f64 {
        match self {
            Self::Thin | Self::Double => 0.75,
            Self::Thick => 3.0,
        }
    }

    /// As Typst, for the page's `background`, in `colour` where it has one.
    fn code(self, colour: Option<&str>) -> String {
        let paint = colour.map_or_else(String::new, |c| format!(" + rgb({})", string_literal(c)));
        let line = format!("stroke: {}pt{paint}", self.stroke());
        let inside = match self {
            Self::Double => {
                format!(", inset: 3pt, rect(width: 100%, height: 100%, {line})")
            }
            Self::Thin | Self::Thick => String::new(),
        };
        format!("rect(width: 100% - 2cm, height: 100% - 2cm, {line}{inside})")
    }
}

/// A picture behind the words of the pages, such as a letterhead (issue
/// #471). It fills the page, and is cut where the page has another shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Behind {
    /// As the document has it.
    pub path: String,
    /// Only on the first page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
}

impl Behind {
    fn code(&self) -> String {
        let image = format!(
            "image({}, width: 100%, height: 100%, fit: \"cover\")",
            string_literal(&self.path)
        );
        match self.first {
            true => format!("(context if here().page() == 1 {{ {image} }})"),
            false => image,
        }
    }

    /// The picture, and the line round the page over it, that `value` is of
    /// where the line is in `colour`.
    fn read(value: &str, colour: Option<&str>) -> Option<(Self, Option<Frame>)> {
        let node = typst_syntax::parse_code(&value[value.find("image(")? + 6..]);
        let path = node
            .children()
            .next()?
            .cast::<ast::Str>()?
            .get()
            .to_string();
        let frames = std::iter::once(None).chain(Frame::ALL.map(Some));
        frames
            .flat_map(|frame| [(false, frame), (true, frame)])
            .map(|(first, frame)| {
                let path = path.clone();
                (Self { path, first }, frame)
            })
            .find(|(picture, frame)| {
                background(Some(picture), *frame, colour).as_deref() == Some(value)
            })
    }
}

/// `said` where it is a colour of six digits, such as `#1f3a5f`.
fn colour(said: &str) -> Option<&str> {
    let digits = said.strip_prefix('#')?;
    let known = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    known.then_some(said)
}

/// The colour that the line in `background` is said to have.
fn line_colour(background: &str) -> Option<&str> {
    let (_, after) = background.rsplit_once("pt + rgb(\"")?;
    colour(after.get(..7)?)
}

/// The page's `background`: the picture, and the line round the page over it.
fn background(
    picture: Option<&Behind>,
    frame: Option<Frame>,
    colour: Option<&str>,
) -> Option<String> {
    match (picture.map(Behind::code), frame.map(|f| f.code(colour))) {
        (Some(picture), Some(line)) => Some(format!("{picture} + place(center + horizon, {line})")),
        (picture, line) => picture.or(line),
    }
}

/// The header, the footer and the page number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    /// How pages are numbered, as Typst: `"1"`, or `"1 of 1"` with the count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbers: Option<String>,
    /// Whether the number is at the top.
    pub top: bool,
    pub side: Side,
    /// The words of each, empty where there are none.
    pub header: String,
    pub footer: String,
    /// Whether the header has the main heading that each page is under.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chapter: bool,
    /// Whether each is written in Typst that is more than plain words.
    pub header_by_hand: bool,
    pub footer_by_hand: bool,
    /// The function that lays the whole document out, as in
    /// `#show: report`. It may set all of this again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// Whether a part of the document further down sets its own.
    pub later: bool,
    /// Words across every page, such as DRAFT.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mark: String,
    /// Something else is over the pages.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mark_by_hand: bool,
    /// The line round every page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    /// The colour of that line, such as `#1f3a5f`. It is black without.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_colour: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behind: Option<Behind>,
    /// Something else is behind the words of the pages.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub frame_by_hand: bool,
    /// The first page, often a cover, has none of the header, the footer and
    /// the number.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bare_first: bool,
    /// Whether the words are right before the number, as in "Page 1", and not
    /// at a side of their own.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub beside: bool,
}

impl Running {
    /// The colour of the line round the pages, of what is one.
    fn line_colour(&self) -> Option<&str> {
        self.frame_colour.as_deref().and_then(colour)
    }
}

/// What an edge that the first page is without starts and ends with.
const NOT_FIRST: (&str, &str) = ("context if here().page() > 1 { ", " }");

/// The main heading that a page is under (issue #445): the first on it, or the
/// last one before. A page that starts with one says it large enough.
const CHAPTER: &str = "context { let page = here().page(); let all = query(heading.where(level: 1)); let on = all.filter(h => h.location().page() == page); let its = if on != () { on.first() } else { all.filter(h => h.location().page() < page).at(-1, default: none) }; if its != none and (on == () or its.location().position().y > 5cm) { show footnote: none; its.body } }";

/// `words` in large, pale letters from corner to corner of a page of any
/// size, as the page's `foreground`. They are over the text, or a picture as
/// wide as the page would hide them.
fn mark(words: &str) -> String {
    // The letters are about three quarters as wide as they are high, and
    // all of them have to fit across the shorter side.
    let letters = words.chars().count() as f64;
    let size = (125.0 / (0.72 * letters + 1.0)).clamp(2.0, 30.0).round();
    format!(
        "layout(page => rotate(-45deg, text(size: calc.min(page.width, page.height) * {size}%, weight: \"bold\", fill: luma(50%, 20%), {})))",
        string_literal(words)
    )
}

/// The words that [`mark`] made `value` of.
fn read_mark(value: &str) -> Option<String> {
    let words = value.strip_suffix(")))")?;
    let words = &words[words.find("luma(50%, 20%), ")? + 16..];
    let node = typst_syntax::parse_code(words);
    let mut nodes = node.children();
    let words = nodes.next()?.cast::<ast::Str>()?.get().to_string();
    (nodes.next().is_none() && mark(&words) == value).then_some(words)
}

const ARGUMENTS: [&str; 6] = [
    "numbering",
    "number-align",
    "header",
    "footer",
    "foreground",
    "background",
];

/// A number beside the words of an edge: where, and whether with the count.
type Number = (Side, bool);

/// What comes before and after the words of an edge, with the main heading
/// after them where that has a `chapter`.
fn around(number: Option<Number>, chapter: bool) -> (String, String) {
    let heading = match chapter {
        true => format!(" #h(1fr) #{CHAPTER}"),
        false => String::new(),
    };
    let Some((side, count)) = number else {
        return ("[".into(), format!("{heading}]"));
    };
    let count = if count { "both: true" } else { "" };
    let shown = format!("context counter(page).display({count})");
    match side {
        Side::Left => (format!("[#{shown} #h(1fr) "), format!("{heading}]")),
        Side::Center => (
            "grid(columns: (1fr, auto, 1fr), [".into(),
            match chapter {
                true => format!("], {shown}, align(end, {CHAPTER}))"),
                false => format!("], {shown})"),
            },
        ),
        Side::Right => ("[".into(), format!("{heading} #h(1fr) #{shown}]")),
    }
}

/// The main heading with no words before it.
fn chapter_alone(number: Option<Number>) -> String {
    let (before, after) = around(number, true);
    let gap = " #h(1fr) ";
    before + after.strip_prefix(gap).unwrap_or(&after)
}

/// A number with no words beside it, which Typst draws itself but on a first
/// page that is without.
fn alone((side, count): Number) -> String {
    let count = if count { "both: true" } else { "" };
    let across = across(side);
    format!("align({across}, context counter(page).display({count}))")
}

/// What comes before and after words that have the number right after them.
fn together((side, count): Number) -> (String, String) {
    let count = if count { "both: true" } else { "" };
    let across = across(side);
    (
        format!("align({across}, ["),
        format!(" #context counter(page).display({count})])"),
    )
}

/// An edge as Typst. One without words leaves it to Typst.
fn edge(edge: &Edge, bare_first: bool) -> Option<String> {
    let words = edge.words.split_ascii_whitespace().collect::<Vec<_>>();
    let words = words.join(" ");
    let (number, chapter) = (edge.number, edge.chapter);
    let (before, after) = match number.filter(|_| edge.beside && !chapter) {
        Some(number) => together(number),
        None => around(number, chapter),
    };
    let inside = match words.is_empty() {
        true if chapter => chapter_alone(number),
        true => alone(number.filter(|_| bare_first)?),
        false => format!("{before}{}{after}", escape_markup(&words)),
    };
    let (start, end) = if bare_first { NOT_FIRST } else { ("", "") };
    Some(format!("{start}{inside}{end}"))
}

/// The edge that `raw` is on the pages that have it, and whether the first is
/// without.
fn not_first(raw: &str) -> (&str, bool) {
    let inside = raw.strip_prefix(NOT_FIRST.0);
    match inside.and_then(|i| i.strip_suffix(NOT_FIRST.1)) {
        Some(inside) => (inside, true),
        None => (raw, false),
    }
}

/// What an edge that [`edge`] wrote has.
#[derive(Default)]
struct Edge {
    words: String,
    chapter: bool,
    number: Option<Number>,
    /// Whether the number is right after the words.
    beside: bool,
}

/// The words of an edge and what is beside them, where it is one that [`edge`]
/// would write.
fn read_edge(raw: &str) -> Option<Edge> {
    let (raw, bare_first) = not_first(raw);
    let numbers = [Side::Left, Side::Center, Side::Right]
        .into_iter()
        .flat_map(|side| [Some((side, false)), Some((side, true))]);
    let mut lone = numbers.clone().flatten().filter(|_| bare_first);
    if let Some(number) = lone.find(|n| alone(*n) == raw) {
        return Some(Edge {
            number: Some(number),
            ..Edge::default()
        });
    }
    let mut besides = numbers.clone().flatten().filter_map(|number| {
        let (before, after) = together(number);
        let words = plain(raw.strip_prefix(&*before)?.strip_suffix(&*after)?)?;
        Some(Edge {
            words,
            number: Some(number),
            beside: true,
            ..Edge::default()
        })
    });
    if let Some(edge) = besides.next() {
        return Some(edge);
    }
    let kinds = numbers.chain([None]).flat_map(|n| [(n, true), (n, false)]);
    kinds.into_iter().find_map(|(number, chapter)| {
        let words = if chapter && chapter_alone(number) == raw {
            String::new()
        } else {
            let (before, after) = around(number, chapter);
            plain(raw.strip_prefix(&*before)?.strip_suffix(&*after)?)?
        };
        Some(Edge {
            words,
            chapter,
            number,
            beside: false,
        })
    })
}

/// The words of `markup`, where it is nothing but words on one line.
fn plain(markup: &str) -> Option<String> {
    let root = typst_syntax::parse(markup);
    let word = |node: &SyntaxNode| {
        let text = node.leaf_text();
        match node.kind() {
            SyntaxKind::Text | SyntaxKind::SmartQuote => Some(text.to_string()),
            // A dash, an ellipsis or a space that does not break.
            SyntaxKind::Shorthand => Some(node.cast::<ast::Shorthand>()?.get().to_string()),
            SyntaxKind::Space => (!text.contains('\n')).then(|| " ".to_string()),
            SyntaxKind::Escape => {
                let mut chars = text.chars().skip(1);
                let c = chars.next()?;
                chars.next().is_none().then(|| c.to_string())
            }
            _ => None,
        }
    };
    root.children().map(word).collect()
}

/// Whether a numbering shows the count of pages as well: Typst gives both
/// to a pattern with room for two numbers, and to any function.
fn with_count(numbering: &str) -> bool {
    /// What stands for a number in a Typst pattern.
    const NUMBERS: &str = "1aAiIαΑ*一壹あいアイא가ㄱ١۱१১ক①⓵";
    unquote(numbering).is_none_or(|p| p.chars().filter(|c| NUMBERS.contains(*c)).count() > 1)
}

/// Where a `number-align` puts the number: at the top, and which side.
fn read_align(raw: &str) -> (bool, Side) {
    let mut at = (false, Side::default());
    for word in raw.split('+').map(str::trim) {
        match word {
            "top" => at.0 = true,
            "left" | "start" => at.1 = Side::Left,
            "right" | "end" => at.1 = Side::Right,
            _ => {}
        }
    }
    at
}

fn across(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Center => "center",
        Side::Right => "right",
    }
}

fn write_align(top: bool, side: Side) -> Option<String> {
    let across = across(side);
    match (top, side) {
        (false, Side::Center) => None,
        (false, _) => Some(across.into()),
        (true, _) => Some(format!("top + {across}")),
    }
}

impl Document {
    /// The document's header, footer and page numbers.
    pub fn running(&self) -> Running {
        let page = |name| self.argument("page", name).filter(|v| *v != "auto");
        let mut out = Running {
            numbers: page("numbering")
                .filter(|v| *v != "none")
                .map(str::to_string),
            look: self.look(),
            later: self.changes_later("page", &ARGUMENTS),
            ..Running::default()
        };
        (out.top, out.side) = page("number-align").map(read_align).unwrap_or_default();
        let header = page("header").map(read_edge);
        let footer = page("footer").map(read_edge);
        out.header_by_hand = matches!(header, Some(None));
        // The heading is for the top of the page.
        let footer = footer.map(|f| f.filter(|f| !f.chapter));
        out.footer_by_hand = matches!(footer, Some(None));
        let edges = [page("header"), page("footer")].into_iter().flatten();
        // One by hand may start the same way, and say anything after it.
        out.bare_first = edges
            .filter(|raw| read_edge(raw).is_some())
            .any(|raw| not_first(raw).1);
        for (top, edge) in [(true, header.flatten()), (false, footer.flatten())] {
            let Some(edge) = edge else {
                continue;
            };
            out.chapter |= edge.chapter;
            out.beside |= edge.beside;
            match edge.number {
                Some((side, _)) => {
                    (out.top, out.side) = (top, side);
                    out.numbers.get_or_insert_with(|| "\"1\"".into());
                }
                // Typst leaves its own number out where there are words.
                None if out.top == top => out.numbers = None,
                None => {}
            }
            *(if top {
                &mut out.header
            } else {
                &mut out.footer
            }) = edge.words;
        }
        if let Some(over) = page("foreground").filter(|v| *v != "none") {
            out.mark = read_mark(over).unwrap_or_default();
            out.mark_by_hand = out.mark.is_empty();
        }
        if let Some(behind) = page("background").filter(|v| *v != "none") {
            let colour = line_colour(behind);
            out.frame = Frame::ALL.into_iter().find(|f| f.code(colour) == behind);
            if let Some((picture, frame)) = Behind::read(behind, colour) {
                (out.behind, out.frame) = (Some(picture), frame);
            }
            let colour = colour.filter(|_| out.frame.is_some());
            out.frame_colour = colour.map(str::to_owned);
            out.frame_by_hand = out.frame.is_none() && out.behind.is_none();
        }
        out
    }

    /// The function a top-level `#show: name` hands the document to.
    fn look(&self) -> Option<String> {
        let rules = self.src.root().children();
        let mut rules = rules.filter(|n| n.kind() == SyntaxKind::ShowRule);
        rules.find_map(|rule| {
            let mut parts = rule.children().filter(|n| !n.kind().is_trivia()).skip(1);
            if parts.next()?.kind() != SyntaxKind::Colon {
                return None;
            }
            let mut called = parts.next()?;
            loop {
                match called.kind() {
                    SyntaxKind::Ident => return Some(called.leaf_text().to_string()),
                    // `report.with(..)`, `report(..)`
                    SyntaxKind::FuncCall | SyntaxKind::FieldAccess => {
                        called = called.children().next()?
                    }
                    _ => return None,
                }
            }
        })
    }

    /// Patch that has the pages numbered, for references to say which, or
    /// nothing where they are or a template sees to them.
    pub(crate) fn ready_pages(&self) -> Option<Patch> {
        let now = self.running();
        let there = now.numbers.is_some() || now.look.is_some() || now.footer_by_hand;
        let numbered = Running {
            numbers: Some("\"1\"".into()),
            top: false,
            ..now
        };
        (!there).then(|| self.set_running(&numbered))?.ok()
    }

    /// Patch that gives the pages this header, footer and number, in one
    /// `#set page(..)`. An edge written by hand is left as it is, so no
    /// number can go there. Apply it with [`Document::apply_locked`].
    pub fn set_running(&self, want: &Running) -> Result<Patch, EditError> {
        let now = self.running();
        let place = |r: &Running| (r.top, r.side, r.beside);
        let number_moves = want.numbers != now.numbers || place(want) != place(&now);
        let by_hand = |top| {
            if top {
                now.header_by_hand
            } else {
                now.footer_by_hand
            }
        };
        if number_moves && want.numbers.is_some() && by_hand(want.top) {
            return Err(EditError::WrongKind);
        }
        let words_change =
            want.header != now.header || want.footer != now.footer || want.chapter != now.chapter;
        let first_changes = want.bare_first != now.bare_first;
        let changed = number_moves || words_change || first_changes;
        let mut changes: Vec<(&str, Option<String>)> = Vec::new();
        if changed {
            // What is written, which may not be what shows: words may hide
            // the number, or be all that prints it.
            let numbers = self.argument("page", "numbering");
            if want.numbers.as_deref() != numbers.filter(|v| !["auto", "none"].contains(v)) {
                changes.push(("numbering", want.numbers.clone()));
            }
            let align = self.argument("page", "number-align");
            let placed = align.map(read_align).unwrap_or_default();
            if want.numbers.is_none() {
                changes.push(("number-align", None));
            } else if placed != (want.top, want.side) {
                changes.push(("number-align", write_align(want.top, want.side)));
            }
        }
        for (name, top, words, was) in [
            ("header", true, &want.header, &now.header),
            ("footer", false, &want.footer, &now.footer),
        ] {
            // Left as it is written where nothing on it changes.
            let moves = number_moves || first_changes;
            let on = |r: &Running| moves && r.numbers.is_some() && r.top == top;
            let chapter = top && want.chapter;
            let first = first_changes && (chapter || !words.is_empty());
            let heading = top && want.chapter != now.chapter;
            if by_hand(top) || !(words != was || heading || first || on(want) || on(&now)) {
                continue;
            }
            let number = want.numbers.as_deref().filter(|_| want.top == top);
            let edge = Edge {
                words: words.clone(),
                chapter,
                number: number.map(|n| (want.side, with_count(n))),
                beside: want.beside,
            };
            changes.push((name, self::edge(&edge, want.bare_first)));
        }

        if want.mark != now.mark && !now.mark_by_hand {
            let words = Some(&want.mark).filter(|w| !w.is_empty());
            changes.push(("foreground", words.map(|w| mark(w))));
        }
        let is = |r: &Running| background(r.behind.as_ref(), r.frame, r.line_colour());
        if is(want) != is(&now) && !now.frame_by_hand {
            let behind = is(want);
            changes.push(("background", behind));
        }

        // One argument at a time, each read afresh, as a single patch: the
        // part of the source they change, and what it comes to.
        let mut doc: Option<Document> = None;
        let mut before = 0..0;
        let mut after = 0..0;
        for (name, value) in changes {
            let current = doc.as_ref().unwrap_or(self);
            let old = current.argument("page", name);
            if old == value.as_deref() {
                continue;
            }
            let patch = current.argument_patch("page", name, value.as_deref(), true)?;
            let mut text = current.source().to_string();
            text.replace_range(patch.range.clone(), &patch.text);
            if doc.is_none() {
                before = patch.range.clone();
                after = patch.range.clone();
            }
            let start = after.start.min(patch.range.start);
            let end = after.end.max(patch.range.end);
            before = before.start - (after.start - start)..before.end + (end - after.end);
            after = start..end - patch.range.len() + patch.text.len();
            doc = Some(Document::open(&text, self.config.clone()));
        }
        let text = doc.map_or(String::new(), |d| d.source()[after].to_string());
        Ok(Patch {
            range: before,
            text,
        })
    }
}
