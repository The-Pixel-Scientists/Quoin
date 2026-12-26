//! What would stop somebody using the finished document (#188): someone who
//! listens to it, or moves through it by its headings.
//!
//! It reads the pages of the last good compile, not the source, so it covers
//! every file and what a template adds, and knows what Typst made of each
//! part. Decoration, such as a page's header, is passed over.

use std::collections::HashSet;
use std::ops::ControlFlow;

use serde::Serialize;
use typst::foundations::{Content, NativeElement, Smart, StyleChain};
use typst::introspection::{Introspector, Location, Tag};
use typst::layout::{Frame, FrameItem, HideElem, RepeatElem};
use typst::math::EquationElem;
use typst::model::{
    Destination, Document, EnumElem, FigureElem, FootnoteElem, HeadingElem, LinkElem, LinkTarget,
    ListElem, ParElem, TableCell, TableChild, TableElem, TableItem,
};
use typst::pdf::ArtifactElem;
use typst::syntax::{FileId, Span, SyntaxKind, SyntaxNode, VirtualRoot};
use typst::text::RawElem;
use typst::visualize::ImageElem;
use typst::{World, WorldExt};
use typst_layout::PagedDocument;

use crate::data::DATA_FILE;
use crate::{Compiler, QuoinWorld, SLOT_LINK, file_name};

/// What is wrong, by the name the interface knows it as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Problem {
    NoTitle,
    /// Nothing says which language it is in, so it is read out as English.
    NoLanguage,
    /// The first heading is not a main heading.
    FirstHeading {
        level: usize,
    },
    /// A heading more than one level below the one before it.
    SkippedHeading {
        level: usize,
        after: usize,
    },
    EmptyHeading,
    PictureAlt,
    /// A chart or drawing in a figure with nothing said in words.
    ChartAlt,
    EquationAlt,
    TableHeader,
    /// A link whose words do not say where it goes, such as "here".
    VagueLink,
}

/// One thing to put right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    #[serde(flatten)]
    pub problem: Problem,
    /// What tells it apart from others like it: a heading's words, or a
    /// picture's file.
    pub words: String,
    /// The page it is on, from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<usize>,
    /// The file of the document it is written in. Nothing when it comes from
    /// a package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Where in that file, in bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<(usize, usize)>,
}

/// As many as are listed. Someone with more has plenty to be going on with,
/// and finding the place of each takes time on every keystroke.
pub const MOST: usize = 300;

/// Link words that mean nothing on their own, in small letters.
const VAGUE: &[&str] = &[
    "click",
    "click here",
    "click this",
    "click this link",
    "details",
    "find out more",
    "follow this link",
    "here",
    "learn more",
    "link",
    "more",
    "more details",
    "more info",
    "more information",
    "page",
    "read",
    "read here",
    "read more",
    "see here",
    "see more",
    "site",
    "source",
    "the link",
    "this",
    "this link",
    "this page",
    "this site",
    "this website",
    "website",
];

impl Compiler {
    /// What to put right for people who use the document with a screen
    /// reader or by its headings, in reading order, from the last good
    /// compile.
    pub fn findings(&self) -> Vec<Finding> {
        self.last
            .as_ref()
            .map(|document| check(document, &self.world))
            .unwrap_or_default()
    }
}

fn check(document: &PagedDocument, world: &QuoinWorld) -> Vec<Finding> {
    let mut walk = Walk {
        world,
        out: Vec::new(),
        open: Vec::new(),
        seen: HashSet::new(),
        described: HashSet::new(),
        page: 0,
        last_level: 0,
    };
    for content in document.introspector().query(&FigureElem::ELEM.select()) {
        if let Some(figure) = content.to_packed::<FigureElem>()
            && floats(figure)
            && said(figure.alt.get_ref(StyleChain::default()).as_deref())
        {
            let _ = figure.body.traverse(&mut |inside| -> ControlFlow<()> {
                walk.described.insert(inside.span());
                ControlFlow::Continue(())
            });
        }
    }
    let title = document.info().title.as_deref().unwrap_or_default();
    if title.trim().is_empty() {
        walk.add(Problem::NoTitle, String::new(), None);
    }
    if document.info().locale.is_auto() || !names_language(world) {
        walk.add(Problem::NoLanguage, String::new(), None);
    }
    for (page, drawn) in document.pages().iter().enumerate() {
        walk.page = page;
        walk.frame(&drawn.frame);
    }
    walk.out
}

/// Whether `figure` goes to the top or the foot of a page. What it holds is
/// drawn there, and not where the figure begins and ends.
fn floats(figure: &FigureElem) -> bool {
    figure.placement.get(StyleChain::default()).is_some()
}

/// Whether `content` is read out by itself, or looked at for what it lacks.
fn reads(content: &Content) -> bool {
    content.is::<ParElem>()
        || content.is::<ListElem>()
        || content.is::<EnumElem>()
        || content.is::<RawElem>()
        || content.is::<FootnoteElem>()
}

/// Whether what is at `span` comes from the file of Quoin's own that draws
/// charts. A table it writes is still a table, and looked at as one.
fn drawn_by_quoin(span: Span) -> bool {
    span.id().is_some_and(|id| file_name(id) == DATA_FILE)
}

/// A figure that is open, and what it holds so far.
struct Figure {
    span: Span,
    words: String,
    described: bool,
    /// It holds words, a table or a picture, which are looked at on their own.
    readable: bool,
}

struct Open {
    at: Location,
    /// Nothing in here is read out.
    decoration: bool,
    figure: Option<Figure>,
    /// It has words of its own that stand for all it holds.
    described: bool,
    page: usize,
}

struct Walk<'a> {
    world: &'a QuoinWorld,
    out: Vec<Finding>,
    open: Vec<Open>,
    /// A header row or a heading in a running head is drawn on every page,
    /// but is one thing.
    seen: HashSet<Location>,
    /// What stands in a figure that floats and has words for all of it.
    described: HashSet<Span>,
    page: usize,
    last_level: usize,
}

impl Walk<'_> {
    fn frame(&mut self, frame: &Frame) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => self.frame(&group.frame),
                FrameItem::Tag(Tag::Start(content, _)) => self.start(content),
                FrameItem::Tag(Tag::End(at, ..)) => self.end(*at),
                _ => {}
            }
        }
    }

    fn add(&mut self, problem: Problem, words: String, place: Option<(Span, usize)>) {
        if self.out.len() >= MOST {
            return;
        }
        let (file, range) = place
            .and_then(|(span, _)| {
                let id = span.id()?;
                let range = self.world.range(span)?;
                matches!(id.root(), VirtualRoot::Project)
                    .then(|| (file_name(id), (range.start, range.end)))
            })
            .unzip();
        self.out.push(Finding {
            problem,
            words: shorten(&words),
            page: place.map(|(_, page)| page),
            file,
            range,
        });
    }

    fn start(&mut self, content: &Content) {
        let Some(at) = content.location() else {
            return;
        };
        let decoration = content.is::<ArtifactElem>()
            || content.is::<HideElem>()
            || content.is::<RepeatElem>()
            || self.open.last().is_some_and(|o| o.decoration);
        let within = self.open.iter().any(|o| o.described)
            || !content.span().is_detached() && self.described.contains(&content.span());
        let mut open = Open {
            at,
            decoration,
            figure: None,
            described: false,
            page: self.page,
        };
        let again = !self.seen.insert(at);
        if !decoration && !again {
            let place = Some((content.span(), self.page));
            if let Some(figure) = content.to_packed::<FigureElem>() {
                let described = said(figure.alt.get_ref(StyleChain::default()).as_deref());
                open.described = described;
                let mut looked_at = |c: Content| {
                    let own = c.is::<ImageElem>()
                        || c.is::<EquationElem>()
                        || c.is::<TableElem>()
                        || reads(&c) && !drawn_by_quoin(c.span());
                    if own {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                };
                let readable = floats(figure) && figure.body.traverse(&mut looked_at).is_break();
                open.figure = Some(Figure {
                    span: content.span(),
                    words: figure
                        .caption
                        .get_cloned(StyleChain::default())
                        .map(|c| c.body.plain_text().to_string())
                        .unwrap_or_default(),
                    described,
                    readable,
                });
            } else if reads(content) {
                // The names along the axes of a chart do not say what it shows (#271).
                if !drawn_by_quoin(content.span()) {
                    self.in_figure();
                }
            } else if let Some(heading) = content.to_packed::<HeadingElem>() {
                let words = heading.body.plain_text();
                let level = heading.resolve_level(StyleChain::default()).get();
                if words.trim().is_empty() {
                    self.add(Problem::EmptyHeading, String::new(), place);
                }
                let after = self.last_level;
                if after == 0 && level > 1 {
                    self.add(Problem::FirstHeading { level }, words.to_string(), place);
                } else if level > after + 1 {
                    let skipped = Problem::SkippedHeading { level, after };
                    self.add(skipped, words.to_string(), place);
                }
                self.last_level = level;
            } else if let Some(image) = content.to_packed::<ImageElem>() {
                self.in_figure();
                if !within && !said(image.alt.get_ref(StyleChain::default()).as_deref()) {
                    let name = self.named(content.span());
                    self.add(Problem::PictureAlt, name, place);
                }
            } else if let Some(equation) = content.to_packed::<EquationElem>() {
                self.in_figure();
                if !within && !said(equation.alt.get_ref(StyleChain::default()).as_deref()) {
                    let words = self.written(content.span());
                    self.add(Problem::EquationAlt, words, place);
                }
                // An equation in an equation is part of it.
                open.described = true;
            } else if let Some(table) = content.to_packed::<TableElem>() {
                self.in_figure();
                if !within && let Some(first) = without_header(&table.children) {
                    self.add(Problem::TableHeader, first, place);
                }
            } else if let Some(link) = content.to_packed::<LinkElem>()
                && let LinkTarget::Dest(Destination::Url(url)) = &link.dest
                && !url.starts_with(SLOT_LINK)
            {
                let words = link.body.plain_text();
                if vague(&words) {
                    self.add(Problem::VagueLink, words.to_string(), place);
                }
            }
        }
        self.open.push(open);
    }

    fn end(&mut self, at: Location) {
        let Some(i) = self.open.iter().rposition(|o| o.at == at) else {
            return;
        };
        let open = self.open.remove(i);
        if let Some(figure) = open.figure {
            if figure.readable {
                // What is in a figure is in the figure around it too.
                self.in_figure();
            } else if !figure.described {
                let place = Some((figure.span, open.page));
                self.add(Problem::ChartAlt, figure.words, place);
            }
        }
    }

    fn in_figure(&mut self) {
        if let Some(figure) = self.open.iter_mut().rev().find_map(|o| o.figure.as_mut()) {
            figure.readable = true;
        }
    }

    /// The source at `span`.
    fn written(&self, span: Span) -> String {
        let text = || {
            let source = self.world.source(span.id()?).ok()?;
            Some(source.text().get(self.world.range(span)?)?.to_string())
        };
        text().unwrap_or_default()
    }

    /// The file named in the call at `span`, without its folder.
    fn named(&self, span: Span) -> String {
        let call = self.written(span);
        let path = call.split('"').nth(1).unwrap_or_default();
        path.rsplit('/').next().unwrap_or_default().to_string()
    }
}

fn said(words: Option<&str>) -> bool {
    words.is_some_and(|w| !w.trim().is_empty())
}

/// The first few words, on one line.
fn shorten(words: &str) -> String {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(60) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line,
    }
}

fn vague(words: &str) -> bool {
    let plain = words
        .trim_matches(|c: char| !c.is_alphanumeric())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    VAGUE.contains(&plain.as_str())
}

/// The words of the first row of a table that has no header row. Nothing
/// when it has one, or has no cells, or a third of them or more are empty:
/// that is one to fill in, such as places to sign.
fn without_header(children: &[TableChild]) -> Option<String> {
    let mut words = Vec::new();
    let (mut cells, mut empty) = (0, 0);
    for child in children {
        match child {
            TableChild::Header(_) => return None,
            TableChild::Item(TableItem::Cell(cell)) => {
                if is_header(cell) {
                    return None;
                }
                let said = cell.body.plain_text().trim().to_string();
                cells += 1;
                empty += usize::from(said.is_empty());
                if words.len() < 4 {
                    words.push(said);
                }
            }
            _ => {}
        }
    }
    (empty * 3 < cells).then(|| words.join(", "))
}

/// Whether `pdf.header-cell` says so.
fn is_header(cell: &TableCell) -> bool {
    matches!(
        cell.kind.get(StyleChain::default()),
        Smart::Custom(typst::pdf::TableCellKind::Header(..))
    )
}

/// Whether any file of the document says which language it is in. Typst takes
/// the language of the first passage that has one for the whole document's, so
/// what it found is not enough: `#text(lang: "fr")[bonjour]` says nothing of
/// the rest.
fn names_language(world: &QuoinWorld) -> bool {
    fn walk(node: &SyntaxNode, from: FileId, next: &mut Vec<FileId>) -> bool {
        let mut children = node.children();
        match node.kind() {
            SyntaxKind::Named => {
                let name = children.next().map(|c| c.leaf_text().to_string());
                if name.is_some_and(|n| n.contains("lang")) {
                    return true;
                }
            }
            SyntaxKind::FuncCall => {
                let name = children.next().map(|c| c.full_text());
                if matches!(name.as_deref(), Some("text" | "raw" | "raw.where")) {
                    // Only of what is in it, which may hold rules of its own.
                    return node
                        .children()
                        .flat_map(|c| c.children())
                        .filter(|c| c.kind() != SyntaxKind::Named)
                        .any(|c| walk(c, from, next));
                }
            }
            SyntaxKind::ModuleInclude | SyntaxKind::ModuleImport => {
                let path = children
                    .find(|c| c.kind() == SyntaxKind::Str)
                    .map(|c| c.leaf_text().trim_matches('"').to_string());
                // A package is not read: a template there may set it.
                if path.as_deref().is_some_and(|p| p.starts_with('@')) {
                    return true;
                }
                if let Some(id) = path.and_then(|p| crate::beside(from, &p)) {
                    next.push(id);
                }
            }
            _ => {}
        }
        node.children().any(|c| walk(c, from, next))
    }
    let mut next = vec![world.main()];
    let mut seen = HashSet::new();
    while let Some(id) = next.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Ok(source) = world.source(id)
            && walk(source.root(), id, &mut next)
        {
            return true;
        }
    }
    false
}
